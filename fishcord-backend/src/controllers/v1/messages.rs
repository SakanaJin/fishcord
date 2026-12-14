use std::{collections::HashSet, sync::OnceLock};
use axum::{
    Router, 
    Json,
    extract::{State, Path, Query},
    routing::{get, post, delete as del, put},
};
use sea_orm::{ 
    ActiveValue::Set, LoaderTrait, ColumnTrait, ActiveModelTrait, DatabaseConnection, TransactionTrait, EntityTrait, QueryTrait, JoinType, QueryFilter, QueryOrder, QuerySelect, RelationTrait,
};
use uuid::Uuid;
use regex::Regex;
use serde::Deserialize;
use itertools::izip;

use super::dtos::{
    MentionsDto,
    PageDto,
    MessagePaginationDto,
    MessageGetDto,
    AttachmentGetDto,
};
use super::gateway::event;
use crate::{
    auth::AuthUser, controllers::v1::dtos::AnyPagination, entities::{attachments, channel_overwrites, channels, message_reactions, message_role_mentions, message_user_mentions, messages}, state::AppState, utils::{
        Response, access::{channel_access, require_member, require_server,}, perms::Perms}
};

const MAX_CONTENT_SIZE: usize = 7777;

pub fn router() -> Router<AppState> {
    Router::new()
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
        return Err(Response::bad_form_field("message", "cannot be empty"));
    }
    if s.chars().count() > MAX_CONTENT_SIZE {
        return Err(Response::bad_form_field("message", format!("message too long: >{MAX_CONTENT_SIZE}")));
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
        .map(|r| r.into())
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