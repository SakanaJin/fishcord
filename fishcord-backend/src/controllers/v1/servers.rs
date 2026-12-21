use axum::{
    Router, 
    Json,
    extract::{State, Path,},
    routing::{get, post, delete as del, put},
};
use sea_orm::{ 
    ActiveValue::Set, ColumnTrait, ActiveModelTrait, DatabaseConnection, TransactionTrait, EntityTrait, QueryTrait, JoinType, QueryFilter, QueryOrder, QuerySelect, RelationTrait,
};
use uuid::Uuid;

use super::dtos::{
    ServerGetDto,
    ServerInfoDto,
    ServerUpdateDto,
    ServerCreateDto,
    MemberGetDto,
    MemberUpdateDto,
    BanDto,
};
use super::gateway::event;
use crate::{
    auth::AuthUser, entities::{bans, channel_overwrites, channels, member_roles, notification_settings, read_states, roles, server_members, servers, users}, state::AppState, utils::{
        Response, access::{effective, load_ctxs, require_member, require_outranks, require_server, server_overwrites,}, perms::{self, Perms}}
};

const MAX_NAME_LENGTH: usize = 100;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/:id", get(get_by_id))
        .route("/me", get(my_servers))
        .route("/", post(create))
        .route("/:id", put(update))
        .route("/:id", del(delete))
        .route("/:id/members", get(members))
        .route("/:id/profile", put(update_profile))
        .route("/:id/leave", post(leave))
        .route("/:server_id/members/:target_id", del(kick))
        .route("/:server_id/bans/:target_id", post(ban))
        .route("/:server_id/bans/:target_id", del(unban))
}

fn check_name(name: &str, field: &str) -> Result<String, Response> {
    let s = name.trim();
    if s.is_empty() {
        return Err(Response::bad_form_field(field.to_string(), "cannot be empty"));
    }
    if s.chars().count() > MAX_NAME_LENGTH {
        return Err(Response::bad_form_field(field.to_string(), "too long: >{MAX_NAME_LENGTH}"));
    }
    Ok(s.to_string())
}

// returns a ServerGetDto with the channels the user is allowed to see
pub async fn get_server(db: &DatabaseConnection, server_id: Uuid, user_id: Uuid) -> Result<ServerGetDto, Response> {
    let ctx = require_member(db, server_id, user_id).await?;
    let ows = server_overwrites(db, server_id).await?;
    let (server, roles, channels) = tokio::try_join!(
        servers::Entity::find_by_id(server_id).one(db),
        roles::Entity::find()
            .filter(roles::Column::ServerId.eq(server_id))
            .order_by_desc(roles::Column::Position)
            .all(db),
        channels::Entity::find()
            .filter(channels::Column::ServerId.eq(server_id))
            .order_by_asc(channels::Column::Position)
            .all(db),
    )?;
    let server = server.ok_or(Response::notfound())?;
    let channels: Vec<channels::Model> = channels.into_iter()
        .filter(|c| effective(&ctx, user_id, ows.iter().filter(|o| o.channel_id == c.id)).contains(Perms::VIEW_CHANNEL))
        .collect();
    let read_states = read_states::Entity::find()
        .filter(read_states::Column::ChannelId.is_in(channels.iter().map(|c| c.id)))
        .filter(read_states::Column::UserId.eq(user_id))
        .all(db)
        .await?;
    let server_dto = ServerGetDto {
        id: server_id,
        name: server.name,
        icon_key: server.icon_key,
        created_at: server.created_at.into(),
        roles: roles.into_iter().map(|r| r.into()).collect(),
        channels: channels.into_iter().map(|c| c.into()).collect(),
        read_states: Some(read_states.into_iter().map(|rs| rs.into()).collect()),
        permissions: ctx.server_perms().bits().to_string()
    };
    Ok(server_dto)
}

// GET /api/v1/servers/:id
pub async fn get_by_id(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    auth: AuthUser
) -> Result<Response<ServerGetDto>, Response> {
    let dto = get_server(&state.db, id, auth.user.id).await?;
    Ok(Response::ok(dto))
}

// GET /api/v1/servers/me
pub async fn my_servers(
    State(state): State<AppState>,
    auth: AuthUser
) -> Result<Response<Vec<ServerInfoDto>>, Response> {
    let rows = servers::Entity::find()
        .join(JoinType::InnerJoin, servers::Relation::ServerMembers.def())
        .filter(server_members::Column::UserId.eq(auth.user.id))
        .find_with_related(read_states::Entity)
        .all(&state.db)
        .await?;

    Ok(
        Response::ok(
            rows.into_iter()
                .map(|row| row.into())
                .collect()
        )
    )
}

// POST /api/v1/servers
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(dto): Json<ServerCreateDto>
) -> Result<Response<ServerGetDto>, Response> {
    let name = check_name(&dto.name, "name")?;

    let sid = Uuid::now_v7();
    let server_active = servers::ActiveModel {
        id: Set(sid),
        name: Set(name),
        owner_id: Set(auth.user.id),
        icon_key: Set(None),
        ..Default::default()
    };
    let everyone_role_active = roles::ActiveModel {
        id: Set(sid),
        server_id: Set(sid),
        name: Set("everyone".to_string()),
        color: Set(None),
        permissions: Set(perms::default_everyone().bits() as i64),
        position: Set(0),
        ..Default::default()
    };
    let server_members_active = server_members::ActiveModel {
        server_id: Set(sid),
        user_id: Set(auth.user.id),
        nickname: Set(None),
        timeout_until: Set(None),
        ..Default::default()
    };
    let tid = Uuid::now_v7();
    let vid = Uuid::now_v7();
    let text_category_active = channels::ActiveModel {
        server_id: Set(Some(sid)),
        parent_id: Set(None),
        last_message_id: Set(None),
        kind: Set("category".to_string()),
        name: Set("Text Channels".to_string()),
        topic: Set(None),
        position: Set(0),
        id: Set(tid),
        ..Default::default()
    };
    let voice_category_active = channels::ActiveModel {
        server_id: Set(Some(sid)),
        parent_id: Set(None),
        last_message_id: Set(None),
        kind: Set("category".to_string()),
        name: Set("Voice Channels".to_string()),
        topic: Set(None),
        position: Set(1),
        id: Set(vid),
        ..Default::default()
    };
    let text_general_active = channels::ActiveModel {
        server_id: Set(Some(sid)),
        parent_id: Set(Some(tid)),
        last_message_id: Set(None),
        kind: Set("text".to_string()),
        name: Set("general".to_string()),
        topic: Set(None),
        position: Set(0),
        ..Default::default()
    };
    let voice_general_active = channels::ActiveModel {
        server_id: Set(Some(sid)),
        parent_id: Set(Some(vid)),
        last_message_id: Set(None),
        kind: Set("voice".to_string()),
        name: Set("general".to_string()),
        topic: Set(None),
        position: Set(0),
        ..Default::default()
    };

    let txn = state.db.begin().await?;
    let server_inserted = server_active.insert(&txn).await?;
    let everyone_role_inserted = everyone_role_active.insert(&txn).await?;
    server_members_active.insert(&txn).await?;
    let text_category_inserted = text_category_active.insert(&txn).await?;
    let voice_category_inserted = voice_category_active.insert(&txn).await?;
    let text_general_inserted = text_general_active.insert(&txn).await?;
    let voice_general_inserted = voice_general_active.insert(&txn).await?;
    txn.commit().await?;

    state.gw_v1.subscribe_user(auth.user.id, sid);
    Ok(
        Response::ok(
            ServerGetDto {
                id: server_inserted.id,
                name: server_inserted.name,
                icon_key: server_inserted.icon_key,
                created_at: server_inserted.created_at.into(),
                roles: vec![everyone_role_inserted.into()],
                channels: vec![
                    text_category_inserted.into(), 
                    voice_category_inserted.into(),
                    text_general_inserted.into(),
                    voice_general_inserted.into(),
                    ],
                permissions: perms::default_everyone().bits().to_string(),
                read_states: None,
            }
        )   
    )
} 

// PUT /api/v1/servers/:id
pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(dto): Json<ServerCreateDto>
) -> Result<Response<ServerUpdateDto>, Response> {
    let ctx = require_member(&state.db, id, auth.user.id).await?;
    require_server(&ctx, Perms::MANAGE_SERVER)?;
    let name = check_name(&dto.name, "name")?;
    let server = servers::Entity::find_by_id(id)
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    let mut server_active: servers::ActiveModel = server.into();
    server_active.name = Set(name);
    let server_updated = server_active.update(&state.db).await?;
    state.gw_v1.dispatch_server(id, &event("SERVER_UPDATE", &ServerUpdateDto::from(server_updated.clone())));
    Ok(Response::ok(server_updated.into()))
}

// DELETE /api/v1/servers/:id
pub async fn delete(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>
) -> Result<Response, Response> {
    let ctx = require_member(&state.db, id, auth.user.id).await?;
    if !ctx.is_owner {
        return Err(Response::forbidden());
    }
    servers::Entity::delete_by_id(id).exec(&state.db).await?;
    state.gw_v1.dispatch_server(id, &event("SERVER_DELETE", &serde_json::json!({"id": id})));
    state.gw_v1.drop_server(id);
    Ok(Response::ok(()))
}

// GET /api/v1/servers/:id/members
pub async fn members(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>
) -> Result<Response<Vec<MemberGetDto>>, Response> {
    require_member(&state.db, id, auth.user.id).await?;
    let rows = server_members::Entity::find()
        .filter(server_members::Column::ServerId.eq(id))
        .find_also_related(users::Entity)
        .find_also_related(member_roles::Entity)
        .order_by_asc(server_members::Column::UserId)
        .consolidate()
        .all(&state.db)
        .await?;

    let members: Vec<MemberGetDto> = rows
        .into_iter()
        .filter_map(|row| MemberGetDto::try_from(row).ok())
        .collect();

    Ok(Response::ok(members))
}

// PUT /api/v1/servers/:id/profile
pub async fn update_profile(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(dto): Json<MemberUpdateDto>
) -> Result<Response<MemberGetDto>, Response> {
    require_member(&state.db, id, auth.user.id).await?;
    let nickname = check_name(&dto.nickname, "nickname")?;
    let member = server_members::Entity::find()
        .filter(server_members::Column::UserId.eq(auth.user.id))
        .filter(server_members::Column::ServerId.eq(id))
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;

    let mut member_active: server_members::ActiveModel = member.into();
    member_active.nickname = Set(Some(nickname));
    let member_inserted = member_active.update(&state.db).await?;
    let roles = member_roles::Entity::find()
        .filter(member_roles::Column::UserId.eq(auth.user.id))
        .filter(member_roles::Column::ServerId.eq(id))
        .all(&state.db)
        .await?;

    let member_dto = MemberGetDto::try_from((member_inserted, vec![auth.user], roles)).unwrap();
    state.gw_v1.dispatch_server(id, &event("MEMBER_UPDATE", &member_dto));
    Ok(Response::ok(member_dto))
}

pub async fn remove_member(state: &AppState, server_id: Uuid, user_id: Uuid) -> Result<(), Response> {
    let txn = state.db.begin().await?;
    let res = server_members::Entity::delete_by_id((server_id, user_id)).exec(&txn).await?;
    if res.rows_affected == 0 {
        return Err(Response::notfound());
    }
    let res = channel_overwrites::Entity::delete_many()
        .filter(channel_overwrites::Column::UserId.eq(user_id))
        .filter(
            channel_overwrites::Column::ChannelId.in_subquery(
                channels::Entity::find()            
                    .select_only()
                    .column(channels::Column::Id)
                    .filter(channels::Column::ServerId.eq(server_id))
                    .into_query(),
            ),
        )
        .exec(&txn)
        .await?;
    if res.rows_affected == 0 {
        return Err(Response::notfound());
    }
    let res = read_states::Entity::delete_many()
        .filter(read_states::Column::UserId.eq(user_id))
        .filter(
            read_states::Column::ChannelId.in_subquery(
                channels::Entity::find()
                    .select_only()
                    .column(channels::Column::Id)
                    .filter(channels::Column::ServerId.eq(server_id))
                    .into_query(),
            ),
        )
        .exec(&txn)
        .await?;
    if res.rows_affected == 0 {
        return Err(Response::notfound());
    }
    let res = notification_settings::Entity::delete_many()
        .filter(notification_settings::Column::UserId.eq(user_id))
        .filter(notification_settings::Column::ServerId.eq(server_id))
        .exec(&txn)
        .await?;
    if res.rows_affected == 0 {
        return Err(Response::notfound());
    }
    txn.commit().await?;
    state.gw_v1.dispatch_server(server_id, &event("MEMBER_REMOVE", &serde_json::json!({"server_id": server_id, "user_id": user_id})));
    state.gw_v1.send_to_user(user_id, &event("SERVER_REMOVE", &serde_json::json!({"server_id": server_id})));
    state.gw_v1.unsubscribe_user(user_id, server_id);
    Ok(())
}

// POST /api/v1/servers/:id/leave
pub async fn leave(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>
) -> Result<Response, Response> {
    let ctx = require_member(&state.db, id, auth.user.id).await?;
    if ctx.is_owner {
        return Err(Response::bad_request("Bro you're the owner you cant leave"));
    }
    remove_member(&state, id, auth.user.id).await?;
    Ok(Response::ok(()))
}

// DELETE /api/v1/servers/:server_id/members/:target_id
pub async fn kick(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((server_id, target_id)): Path<(Uuid, Uuid)>
) -> Result<Response, Response> {
    let actor_ctx = require_member(&state.db, server_id, auth.user.id).await?;
    require_server(&actor_ctx, Perms::KICK_MEMBERS)?;
    if target_id == auth.user.id {
        return Err(Response::bad_request("stop kicking yourself"));
    }
    let target_ctx = require_member(&state.db, server_id, target_id).await.map_err(|_| Response::notfound())?;
    require_outranks(&actor_ctx, &target_ctx)?;
    remove_member(&state, server_id, target_id).await?;
    Ok(Response::ok(()))
}

// POST /api/v1/servers/:server_id/bans/:target_id
pub async fn ban(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((server_id, target_id)): Path<(Uuid, Uuid)>,
    Json(dto): Json<BanDto>
) -> Result<Response, Response> {
    let actor_ctx = require_member(&state.db, server_id, auth.user.id).await?;
    require_server(&actor_ctx, Perms::BAN_MEMBERS)?;
    if target_id == auth.user.id {
        return Err(Response::bad_request("Why?"));
    }
    let target_ctx = load_ctxs(&state.db, server_id, &[target_id]).await?.remove(&target_id);
    if let Some(t) = &target_ctx {
        require_outranks(&actor_ctx, t)?;
    }
    let ban_active = bans::ActiveModel{
        user_id: Set(target_id),
        server_id: Set(server_id),
        banned_by: Set(Some(auth.user.id)),
        reason: Set(Some(dto.reason)),
        ..Default::default()
    };
    ban_active.insert(&state.db).await?;
    Ok(Response::ok(()))
}

// DELETE /api/v1/servers/:server_id/bans/:target_id
pub async fn unban(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((server_id, target_id)): Path<(Uuid, Uuid)>
) -> Result<Response, Response> {
    let actor_ctx = require_member(&state.db, server_id, auth.user.id).await?;
    require_server(&actor_ctx, Perms::BAN_MEMBERS)?;
    bans::Entity::delete_by_id((server_id, target_id)).exec(&state.db).await?;
    Ok(Response::ok(()))
}