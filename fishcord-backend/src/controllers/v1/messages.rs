use std::{collections::HashSet, sync::OnceLock};
use axum::{
    Router, 
    Json,
    extract::{State, Path, Query},
    routing::{get, post, delete as del, put},
};
use sea_orm::{ 
    ActiveValue::Set, DbErr, LoaderTrait, ModelTrait, ColumnTrait, ActiveModelTrait, DatabaseConnection, TransactionTrait, EntityTrait, QueryTrait, QueryFilter, QueryOrder, QuerySelect,
};
use sea_orm::sea_query::{Alias, Expr, OnConflict, ExprTrait, Func};
use uuid::Uuid;
use regex::Regex;
use serde::Deserialize;
use itertools::izip;

use super::dtos::{
    MentionsDto,
    PageDto,
    MessagePaginationDto,
    MessageGetDto,
    MessageCreateDto,
    MessageUpdateDto,
};
use super::link_embeds;
use super::dms;
use super::gateway::event;
use crate::{
    auth::AuthUser, controllers::v1::dtos::AnyPagination, entities::{attachments, channels, member_roles, message_reactions, message_role_mentions, message_user_mentions, messages, read_states, roles, server_members}, state::AppState, utils::{
        Response, access::{self, channel_access,}, link_preview, perms::Perms}
};

const MAX_CONTENT_SIZE: usize = 7777;
const MAX_ATTACHMENTS: usize = 10;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/:id/messages", get(list))
        .route("/:id/messages", post(create))
        .route("/:channel_id/messages/:message_id", put(edit))
        .route("/:channel_id/messages/:message_id", del(delete))
        .route("/:channel_id/messages/:message_id/ack", post(ack))
}

/// Messages store raw text with ID tokens: `<@user_id>`, `<@&role_id>`, plus a literal `@everyone`.
/// (Mentions inside code blocks still count for now.)
pub fn parse_mentions(content: &str) -> MentionsDto {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"<@(&?)([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12})>").unwrap()
    });
    let mut m = MentionsDto::default();
    for cap in re.captures_iter(content) {
        let Ok(id) = Uuid::parse_str(&cap[2]) else { continue };
        let list = if &cap[1] == "&" { &mut m.roles } else { &mut m.users };
        if !list.contains(&id) && list.len() < 50 {
            list.push(id);
        }
    }
    m.everyone = Some(content.contains("@everyone"));
    m
}

fn check_content(s: &str) -> Result<String, Response> {
    let s = s.trim();
    if s.is_empty() {
        return Err(Response::bad_form_field("content", "cannot be empty"));
    }
    if s.chars().count() > MAX_CONTENT_SIZE {
        return Err(Response::bad_form_field("content", format!("message too long: >{MAX_CONTENT_SIZE}")));
    }
    Ok(s.to_string())
}

#[derive(Deserialize)]
pub struct ListQuery {
    before: Option<Uuid>, // defaults to newest
    limit: Option<u64>,
}

// GET /api/v1/channels/:id/messages
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Query(query): Query<ListQuery>
) -> Result<Response<PageDto<MessageGetDto>>, Response> {
    let acc = channel_access(&state.db, id, auth.user.id).await?;
    acc.require(Perms::READ_MESSAGE_HISTORY)?;
    acc.require_text()?;
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let mut messages = messages::Entity::find()
        .filter(messages::Column::ChannelId.eq(id))
        .apply_if(query.before, |q, before| {
            q.filter(messages::Column::Id.lt(before))
        })
        .order_by_desc(messages::Column::Id)
        .limit(limit + 1)
        .all(&state.db)
        .await?;
    let has_more = messages.len() > limit as usize;
    if has_more {
        messages.pop(); // drop the extra lookahead row
    }
    let (
        attachments,
        reactions,
        role_mentions,
        user_mentions
    ) = tokio::try_join!(
        messages.load_many(attachments::Entity, &state.db),
        messages.load_many(message_reactions::Entity, &state.db),
        messages.load_many(message_role_mentions::Entity, &state.db),
        messages.load_many(message_user_mentions::Entity, &state.db),
    )?;
    let items: Vec<MessageGetDto> = izip!(messages, attachments, reactions, role_mentions, user_mentions)
        .map(|r| MessageGetDto::build(r, Some(auth.user.id)))
        .collect();
    Ok(
        Response::ok(
            PageDto {
                items: items,
                pagination: AnyPagination::Message(MessagePaginationDto {
                    page_size: limit,
                    has_more: has_more,
                }),
            }
        )
    )
}

#[allow(clippy::too_many_arguments)]
async fn update_read_states(
    db: &DatabaseConnection,
    server_id: Uuid,
    channel_id: Uuid,
    message_id: Uuid,
    author_id: Uuid,
    users: &[Uuid],
    roles: &[Uuid],
    everyone: bool,
) -> Result<(), DbErr> {
    let read_state = read_states::ActiveModel {
        user_id: Set(author_id),
        channel_id: Set(channel_id),
        server_id: Set(Some(server_id)),
        last_read_message_id: Set(Some(message_id)),
        mention_count: Set(0),
        ..Default::default()
    };
    read_states::Entity::insert(read_state)
        .on_conflict(
            OnConflict::columns([
                read_states::Column::UserId,
                read_states::Column::ChannelId,
            ])
            .update_column(read_states::Column::LastReadMessageId)
            .value(read_states::Column::MentionCount, Expr::val(0))
            .to_owned(),
        )
        .exec(db)
        .await?;
    
    let mut recipients: HashSet<Uuid> = users.iter().copied().collect();
    if !roles.is_empty() {
        let v: Vec<Uuid> = member_roles::Entity::find()
            .select_only()
            .column(member_roles::Column::UserId)
            .distinct()
            .filter(member_roles::Column::ServerId.eq(server_id))
            .filter(member_roles::Column::RoleId.is_in(roles.iter().copied()))
            .into_tuple::<Uuid>()
            .all(db)
            .await?;
        recipients.extend(v);
    }
    if everyone {
        let v: Vec<Uuid> = server_members::Entity::find()
            .select_only()
            .column(server_members::Column::UserId)
            .filter(server_members::Column::ServerId.eq(server_id))
            .into_tuple::<Uuid>()
            .all(db)
            .await?;
        recipients.extend(v);
    }
    recipients.remove(&author_id);
    if recipients.is_empty() {
        return Ok(());
    }
    let candidates: Vec<Uuid> = recipients.into_iter().collect();
    let notify = access::users_who_can_view(db, server_id, channel_id, &candidates).await?;
    if notify.is_empty() {
        return Ok(());
    }
    read_states::Entity::insert_many(notify.iter().copied().map(|user_id| {
        read_states::ActiveModel {
            user_id: Set(user_id),
            channel_id: Set(channel_id),
            server_id: Set(Some(server_id)),
            mention_count: Set(1),
            ..Default::default()
        }
    }))
    .on_conflict(
        OnConflict::columns([
            read_states::Column::UserId,
            read_states::Column::ChannelId,
        ])
        .value(
            read_states::Column::MentionCount,
            Expr::col((read_states::Entity, read_states::Column::MentionCount)).add(1),
        )
        .to_owned(),
    )
    .exec(db)
    .await?;
    Ok(())
}

// POST /api/v1/channels/:id/messages
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(dto): Json<MessageCreateDto>
) -> Result<Response<MessageGetDto>, Response> {
    let acc = channel_access(&state.db, id, auth.user.id).await?;
    acc.require(Perms::SEND_MESSAGES)?;
    acc.require_text()?;
    let mut att_ids = dto.attachment_ids.clone();
    att_ids.sort();
    att_ids.dedup();
    if att_ids.len() > MAX_ATTACHMENTS {
        return Err(Response::bad_request("too many attachments"));
    }
    if !att_ids.is_empty() {
        acc.require(Perms::ATTACH_FILES)?;
    }
    let content = dto.content.trim().to_string();
    if content.is_empty() && att_ids.is_empty() {
        return Err(Response::bad_form_field("content", "cannot be empty"));
    }
    if content.chars().count() > MAX_CONTENT_SIZE {
        return Err(Response::bad_form_field("content", format!("message too long: >{MAX_CONTENT_SIZE}")));
    }
    let mut mention_dto = parse_mentions(&content);

    match acc.server_id {
        Some(sid) => {
            // users: only people who are actually in this server
            if !mention_dto.users.is_empty() {
                let members: HashSet<Uuid> = server_members::Entity::find()
                    .filter(server_members::Column::ServerId.eq(sid))
                    .filter(server_members::Column::UserId.is_in(mention_dto.users.clone()))
                    .all(&state.db)
                    .await?
                    .into_iter()
                    .map(|m| m.user_id)
                    .collect();
                mention_dto.users.retain(|u| members.contains(u));
            }
            // roles + @everyone need MENTION_EVERYONE, and roles must belong to this server
            if !acc.perms.contains(Perms::MENTION_EVERYONE) {
                mention_dto.roles.clear();
                mention_dto.everyone = Some(false);
            } else if !mention_dto.roles.is_empty() {
                let valid: HashSet<Uuid> = roles::Entity::find()
                    .filter(roles::Column::ServerId.eq(sid))
                    .filter(roles::Column::Id.is_in(mention_dto.roles.clone()))
                    .all(&state.db)
                    .await?
                    .into_iter()
                    .map(|r| r.id)
                    .collect();
                mention_dto.roles.retain(|r| valid.contains(r) && *r != sid); // never the @everyone role itself
            }
        }
        None => {
            // a DM: only the two people can be mentioned, and there are no roles
            mention_dto.users.retain(|u| acc.participants.contains(u));
            mention_dto.roles.clear();
            mention_dto.everyone = Some(false);
        }
    }

    let message_id = Uuid::now_v7();
    let txn = state.db.begin().await?;
    let message = messages::ActiveModel {
        id: Set(message_id),
        channel_id: Set(id),
        author_id: Set(Some(auth.user.id)),
        content: Set(content.clone()),
        reply_to_id: Set(dto.reply_to_id),
        mention_everyone: Set(mention_dto.everyone.unwrap_or(false)),
        ..Default::default()
    }
    .insert(&txn)
    .await?;
    if !att_ids.is_empty() {
        let res = attachments::Entity::update_many()
            .col_expr(attachments::Column::MessageId, Expr::value(message_id))
            .filter(attachments::Column::Id.is_in(att_ids.clone()))
            .filter(attachments::Column::UploaderId.eq(auth.user.id))
            .filter(attachments::Column::MessageId.is_null())
            .exec(&txn)
            .await?;
        if res.rows_affected != att_ids.len() as u64 {
            return Err(Response::bad_request("invalid attachment"));
        }
    }
    if !mention_dto.roles.is_empty() {
        message_role_mentions::Entity::insert_many(
            mention_dto.roles.clone().into_iter().map(|role_id| 
                message_role_mentions::ActiveModel {
                    message_id: Set(message_id),
                    role_id: Set(role_id),
                }
            )
        )
        .exec(&txn)
        .await?;
    }
    if !mention_dto.users.is_empty() {
        message_user_mentions::Entity::insert_many(
            mention_dto.users.clone().into_iter().map(|user_id|
                message_user_mentions::ActiveModel {
                    message_id: Set(message_id),
                    user_id: Set(user_id),
                }
            )
        )
        .exec(&txn)
        .await?;
    }
    channels::Entity::update_many()
        .col_expr(channels::Column::LastMessageId, Expr::value(message_id))
            .filter(channels::Column::Id
            .eq(id))
            .exec(&txn).await?;
    txn.commit().await?;
    let (
        attachments,
        reactions,
        role_mentions,
        user_mentions
    ) = tokio::try_join!(
        message.find_related(attachments::Entity).all(&state.db),
        message.find_related(message_reactions::Entity).all(&state.db),
        message.find_related(message_role_mentions::Entity).all(&state.db),
        message.find_related(message_user_mentions::Entity).all(&state.db),
    )?;
    let message_get_dto: MessageGetDto = (message, dto.snowflake_id, attachments, reactions, role_mentions, user_mentions).into();
    match acc.server_id {
        Some(sid) => { update_read_states(&state.db, sid, id, message_id, auth.user.id, &mention_dto.users, &mention_dto.roles, mention_dto.everyone.unwrap_or(false)).await? }
        None => {
            if let Err(e) = dms::bump_dm_read_state(&state.db, id, message_id, auth.user.id, &acc.participants).await {
                tracing::error!("updating dm read state failed {e}");
            }
        }
    }
    acc.dispatch(&state, &event("MESSAGE_CREATE", &message_get_dto)).await;
    link_embeds::spawn(state.clone(), acc.audience(), message_id, content, false);
    Ok(Response::ok(message_get_dto))
}

// PUT /api/v1/channels/:channel_id/messages/:message_id
pub async fn edit(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((channel_id, message_id)): Path<(Uuid, Uuid)>,
    Json(dto): Json<MessageUpdateDto>
) -> Result<Response<MessageGetDto>, Response> {
    let acc = channel_access(&state.db, channel_id, auth.user.id).await?;
    acc.require(Perms::SEND_MESSAGES)?;
    let message = messages::Entity::find_by_id(message_id)
        .filter(messages::Column::ChannelId.eq(channel_id))
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    if auth.user.id != message.author_id.unwrap() {
        return Err(Response::forbidden());
    }
    let content = check_content(&dto.content)?;
    let mut message_active: messages::ActiveModel = message.into();
    message_active.content = Set(content.clone());
    message_active.edited_at = Set(Some(chrono::Utc::now().into()));
    let message_inserted = message_active.update(&state.db).await?;
    let (
        attachments,
        reactions,
        role_mentions,
        user_mentions
    ) = tokio::try_join!(
        message_inserted.find_related(attachments::Entity).all(&state.db),
        message_inserted.find_related(message_reactions::Entity).all(&state.db),
        message_inserted.find_related(message_role_mentions::Entity).all(&state.db),
        message_inserted.find_related(message_user_mentions::Entity).all(&state.db),
    )?;
    let message_get_dto: MessageGetDto = (message_inserted, attachments, reactions, role_mentions, user_mentions).into();
    link_embeds::spawn(state.clone(), acc.audience(), message_id, content, true);
    acc.dispatch(&state, &event("MESSAGE_UPDATE", &message_get_dto)).await;
    Ok(Response::ok(message_get_dto))
}

// DELETE /api/v1/channels/:channel_id/messages/:message_id
pub async fn delete(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((channel_id, message_id)): Path<(Uuid, Uuid)>
) -> Result<Response, Response> {
    let acc = channel_access(&state.db, channel_id, auth.user.id).await?;
    let message = messages::Entity::find_by_id(message_id)
        .filter(messages::Column::ChannelId.eq(channel_id))
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    if message.author_id.unwrap() != auth.user.id {
        acc.require(Perms::MANAGE_MESSAGES)?;
    }
    let attachments = message.find_related(attachments::Entity).all(&state.db).await?;
    for k in link_preview::image_keys(&message.embeds) { 
        crate::utils::media::delete(&k).await; 
    }
    message.delete(&state.db).await?;
    for attachment in attachments {
        crate::utils::media::delete(&attachment.storage_key).await;
    }
    let payload = &event("MESSAGE_DELETE", &serde_json::json!({"id": message_id, "channel_id": channel_id}));
    acc.dispatch(&state, &payload).await;
    Ok(Response::ok(()))
}

// POST /api/v1/channels/:channel_id/messages/:message_id/ack
pub async fn ack(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((channel_id, message_id)): Path<(Uuid, Uuid)>
) -> Result<Response, Response> {
    let acc = channel_access(&state.db, channel_id, auth.user.id).await?;
    let rs_active = read_states::ActiveModel {
        user_id: Set(auth.user.id),
        channel_id: Set(channel_id),
        server_id: Set(acc.server_id),
        last_read_message_id: Set(Some(message_id)),
        mention_count: Set(0),
    };
    read_states::Entity::insert(rs_active)
        .on_conflict(
            OnConflict::columns([
                read_states::Column::UserId,
                read_states::Column::ChannelId,
            ])
            .values([
                (
                    read_states::Column::LastReadMessageId,
                    Func::greatest([
                        Expr::col((
                            read_states::Entity,
                            read_states::Column::LastReadMessageId,
                        )),
                        Expr::col((
                            Alias::new("excluded"),
                            read_states::Column::LastReadMessageId,
                        )),
                    ])
                    .into(),
                ),
                (read_states::Column::MentionCount, Expr::val(0)),
            ])
            .to_owned(),
        )
        .exec(&state.db)
        .await?;
    Ok(Response::ok(()))
}