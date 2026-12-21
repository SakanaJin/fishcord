use axum::{
    Router, 
    Json,
    extract::{State, Path,},
    routing::{post, delete as del, put},
};
use sea_orm::{ 
    ActiveValue::Set, ColumnTrait, Condition, ActiveModelTrait, EntityTrait, QueryFilter, sea_query::{Expr, ExprTrait, OnConflict},
};
use uuid::Uuid;

use super::dtos::{
    ChannelCreateDto,
    ChannelGetDto,
    ChannelUpdateDto,
    OverwriteCreateUpdateDto,
};
use super::gateway::event;
use crate::{
    auth::{AuthUser}, entities::{channel_overwrites, channels}, state::AppState, utils::{
        Response, access::{channel_access, require_member, require_server,}, perms::{Perms}}
};

const MAX_NAME_LENGTH: usize = 100;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/servers/:id", post(create))
        .route("/:id", put(update))
        .route("/:id", del(delete))
        .route("/:id/overwrites", put(put_overwrite))
        .route("/:channel_id/overwrites/:target_id", del(delete_overwrite))
}

fn check_name(name: &str) -> Result<String, Response> {
    let s = name.trim();
    if s.is_empty() {
        return Err(Response::bad_form_field("name", "cannot be empty"));
    }
    if s.chars().count() > MAX_NAME_LENGTH {
        return Err(Response::bad_form_field("name", format!("name too long: >{MAX_NAME_LENGTH}")));
    }
    Ok(s.to_string())
}

// POST /api/v1/channels/servers/:id
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(dto): Json<ChannelCreateDto>
) -> Result<Response<ChannelGetDto>, Response> {
    let ctx = require_member(&state.db, id, auth.user.id).await?;
    require_server(&ctx, Perms::MANAGE_CHANNELS)?;
    if !matches!(dto.kind.as_str(), "text" | "voice" | "category") {
        return Err(Response::bad_request("how did you do that ?"));
    }
    let name = check_name(&dto.name)?;
    if let Some(parent_id) = dto.parent_id {
        if dto.kind == "category" {
            return Err(Response::bad_request("category cannot be nested"));
        }
        let _parent = channels::Entity::find_by_id(parent_id)
            .one(&state.db)
            .await?
            .ok_or(Response::notfound())?;
    }
    let channel_active = channels::ActiveModel {
        server_id: Set(Some(id)),
        parent_id: Set(dto.parent_id),
        kind: Set(dto.kind),
        name: Set(name),
        topic: Set(dto.topic),
        ..Default::default()
    };
    let channel_inserted = channel_active.insert(&state.db).await?;
    state.gw_v1.dispatch_channel(&state.db, id, channel_inserted.id, &event("CHANNEL_CREATE", &ChannelGetDto::from(channel_inserted.clone()))).await;
    Ok(Response::ok(channel_inserted.into()))
}

// PUT /api/v1/channels/:id
pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(dto): Json<ChannelUpdateDto>
) -> Result<Response<ChannelGetDto>, Response> {
    let acc = channel_access(&state.db, id, auth.user.id).await?;
    acc.require(Perms::MANAGE_CHANNELS)?;
    let server_id = acc.require_server_channel()?;
    let channel = channels::Entity::find_by_id(id)
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    let mut channel_active: channels::ActiveModel = channel.into();
    if let Some(name) = dto.name {
        let name = check_name(&name)?;
        channel_active.name = Set(name);
    }
    channel_active.topic = Set(dto.topic);
    if let Some(position) = dto.position {
        channel_active.position = Set(position);
    }
    let channel_inserted = channel_active.update(&state.db).await?;
    state.gw_v1.dispatch_channel(&state.db, server_id, id, &event("CHANNEL_UPDATE", &ChannelGetDto::from(channel_inserted.clone()))).await;
    Ok(Response::ok(channel_inserted.into()))
}

// DELETE /api/v1/channels/:id
pub async fn delete(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>
) -> Result<Response, Response> {
    let acc = channel_access(&state.db, id, auth.user.id).await?;
    acc.require(Perms::MANAGE_CHANNELS)?;
    let server_id = acc.require_server_channel()?;
    channels::Entity::delete_by_id(id).exec(&state.db).await?;
    let payload = event("CHANNEL_DELETE", &serde_json::json!({"id": id, "server_id": acc.server_id}));
    state.gw_v1.dispatch_channel(&state.db, server_id, id, &payload).await;
    Ok(Response::ok(()))
}

fn parse_bits(s: &str) -> Result<Perms, Response> {
    let n: u64 = s.parse().map_err(|_| Response::bad_request("permissions must be a decimal integer string"))?;
    Ok(Perms::from_bits_truncate(n))
}

// create or replace a role/member overwrite on a channel
// PUT /api/v1/channels/:id/overwrites
pub async fn put_overwrite(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(dto): Json<OverwriteCreateUpdateDto>
) -> Result<Response, Response> {
    let acc = channel_access(&state.db, id, auth.user.id).await?;
    acc.require(Perms::MANAGE_ROLES)?;
    let server_id = acc.require_server_channel()?;
    let (allow, deny) = (parse_bits(&dto.allow)?, parse_bits(&dto.deny)?);
    if allow.intersects(deny) {
        return Err(Response::bad_request("a permission can't be allowed and denied"));
    }
    if !acc.perms.contains(allow | deny) {
        return Err(Response::forbidden());
    }
    match (dto.role_id, dto.user_id) {
        (Some(role_id), None) => {
            let overwrite_active = channel_overwrites::ActiveModel {
                channel_id: Set(id),
                role_id: Set(Some(role_id)),
                allow: Set(allow.bits() as i64),
                deny: Set(deny.bits() as i64),
                ..Default::default()
            };
            channel_overwrites::Entity::insert(overwrite_active)
                .on_conflict(
                    OnConflict::columns([channel_overwrites::Column::ChannelId, channel_overwrites::Column::RoleId])
                        .target_and_where(Expr::col((channel_overwrites::Entity, channel_overwrites::Column::RoleId)).is_not_null())
                        .update_columns([channel_overwrites::Column::Allow, channel_overwrites::Column::Deny])
                        .to_owned(),
                )
                .exec(&state.db)
                .await?;
        }
        (None, Some(target_id)) => {
            require_member(&state.db, server_id, target_id).await.map_err(|_| Response::bad_request("not a member"))?;
            let overwrite_active = channel_overwrites::ActiveModel {
                channel_id: Set(id),
                user_id: Set(Some(target_id)),
                allow: Set(allow.bits() as i64),
                deny: Set(deny.bits() as i64),
                ..Default::default()
            };
            channel_overwrites::Entity::insert(overwrite_active)
                .on_conflict(
                    OnConflict::columns([channel_overwrites::Column::ChannelId, channel_overwrites::Column::UserId])
                        .target_and_where(Expr::col((channel_overwrites::Entity, channel_overwrites::Column::UserId)).is_not_null())
                        .update_columns([channel_overwrites::Column::Allow, channel_overwrites::Column::Deny])
                        .to_owned(),
                )
                .exec(&state.db)
                .await?;
        }
        _ => return Err(Response::bad_request("provide exactly on of role_id or user_id"))
    }

    // visibility may have changed for many people: tell clients to refetch the server
    state.gw_v1.dispatch_server(server_id, &event("CHANNEL_PERMISSIONS_UPDATE", &serde_json::json!({"server_id": acc.server_id, "channel_id": id})));
    Ok(Response::ok(()))
}

// DELETE /api/v1/channels/:channel_id/overwrites/:target_id
pub async fn delete_overwrite(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((channel_id, target_id)): Path<(Uuid, Uuid)>
) -> Result<Response, Response> {
    let acc = channel_access(&state.db, channel_id, auth.user.id).await?;
    acc.require(Perms::MANAGE_ROLES)?;
    let server_id = acc.require_server_channel()?;
    channel_overwrites::Entity::delete_many()
        .filter(channel_overwrites::Column::ChannelId.eq(channel_id))
        .filter(
            Condition::any()
            .add(channel_overwrites::Column::RoleId.eq(target_id))
            .add(channel_overwrites::Column::UserId.eq(target_id)),
        )
        .exec(&state.db)
        .await?;
    // visibility may have changed for many people: tell clients to refetch the server
    state.gw_v1.dispatch_server(server_id, &event("CHANNEL_PERMISSIONS_UPDATE", &serde_json::json!({"server_id": acc.server_id, "channel_id": channel_id})));
    Ok(Response::ok(()))
}