//! Per-user notification preferences. The server only stores them (they sync across devices);
//! the client applies them when deciding what to badge, play a sound for, or toast.
//!
//! One row = one setting. `channel_id = NULL` is the server-wide default; a row with a
//! channel is an override for just that channel. No row means "use the default" ("mentions").
use axum::{
    extract::{Path, Query, State},
    routing::get,
    Json, Router,
};
use chrono::{DateTime, Utc};
use sea_orm::{ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, QueryFilter};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use super::gateway::event;
use crate::{
    auth::AuthUser,
    entities::{channels, notification_settings},
    state::AppState,
    utils::{access::require_member, Response},
};

pub fn router() -> Router<AppState> {
    Router::new().route(
        "/:server_id/notification-settings",
        get(list).put(put_setting).delete(reset),
    )
}

#[derive(Serialize, Clone)]
pub struct NotificationSettingDto {
    pub channel_id: Option<Uuid>,
    /// "all" | "mentions" | "none"
    pub level: String,
    pub muted_until: Option<DateTime<Utc>>,
}

impl From<notification_settings::Model> for NotificationSettingDto {
    fn from(m: notification_settings::Model) -> Self {
        Self { channel_id: m.channel_id, level: m.level, muted_until: m.muted_until.map(Into::into) }
    }
}

#[derive(Deserialize)]
pub struct PutSettingDto {
    pub channel_id: Option<Uuid>,
    pub level: String,
    pub muted_until: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
pub struct ResetQuery {
    pub channel_id: Option<Uuid>,
}

// GET /api/v1/servers/:server_id/notification-settings
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(server_id): Path<Uuid>,
) -> Result<Response<Vec<NotificationSettingDto>>, Response> {
    require_member(&state.db, server_id, auth.user.id).await?;
    let rows = notification_settings::Entity::find()
        .filter(notification_settings::Column::UserId.eq(auth.user.id))
        .filter(notification_settings::Column::ServerId.eq(server_id))
        .all(&state.db)
        .await?;
    Ok(Response::ok(rows.into_iter().map(Into::into).collect()))
}

// PUT /api/v1/servers/:server_id/notification-settings
pub async fn put_setting(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(server_id): Path<Uuid>,
    Json(dto): Json<PutSettingDto>,
) -> Result<Response<NotificationSettingDto>, Response> {
    require_member(&state.db, server_id, auth.user.id).await?;
    if !matches!(dto.level.as_str(), "all" | "mentions" | "none") {
        return Err(Response::bad_form_field("level", "must be all, mentions or none"));
    }
    if let Some(cid) = dto.channel_id {
        channels::Entity::find_by_id(cid)
            .filter(channels::Column::ServerId.eq(server_id))
            .one(&state.db)
            .await?
            .ok_or(Response::bad_request("channel isn't in this server"))?;
    }

    let mut q = notification_settings::Entity::find()
        .filter(notification_settings::Column::UserId.eq(auth.user.id))
        .filter(notification_settings::Column::ServerId.eq(server_id));
    q = match dto.channel_id {
        Some(cid) => q.filter(notification_settings::Column::ChannelId.eq(cid)),
        None => q.filter(notification_settings::Column::ChannelId.is_null()),
    };

    let saved = match q.one(&state.db).await? {
        Some(row) => {
            let mut active: notification_settings::ActiveModel = row.into();
            active.level = Set(dto.level);
            active.muted_until = Set(dto.muted_until.map(Into::into));
            active.update(&state.db).await?
        }
        None => {
            notification_settings::ActiveModel {
                user_id: Set(auth.user.id),
                server_id: Set(server_id),
                channel_id: Set(dto.channel_id),
                level: Set(dto.level),
                muted_until: Set(dto.muted_until.map(Into::into)),
                ..Default::default() // the entity's before_save generates the id
            }
            .insert(&state.db)
            .await?
        }
    };
    let out = NotificationSettingDto::from(saved);
    // keep the user's other devices in sync
    state.gw_v1.send_to_user(
        auth.user.id,
        &event("NOTIFICATION_SETTINGS_UPDATE", &json!({ "server_id": server_id, "setting": out })),
    );
    Ok(Response::ok(out))
}

// DELETE /api/v1/servers/:server_id/notification-settings?channel_id=...
// Without channel_id this resets the server-wide default; with it, that channel's override.
pub async fn reset(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(server_id): Path<Uuid>,
    Query(q): Query<ResetQuery>,
) -> Result<Response, Response> {
    require_member(&state.db, server_id, auth.user.id).await?;
    let mut del = notification_settings::Entity::delete_many()
        .filter(notification_settings::Column::UserId.eq(auth.user.id))
        .filter(notification_settings::Column::ServerId.eq(server_id));
    del = match q.channel_id {
        Some(cid) => del.filter(notification_settings::Column::ChannelId.eq(cid)),
        None => del.filter(notification_settings::Column::ChannelId.is_null()),
    };
    del.exec(&state.db).await?;
    state.gw_v1.send_to_user(
        auth.user.id,
        &event(
            "NOTIFICATION_SETTINGS_DELETE",
            &json!({ "server_id": server_id, "channel_id": q.channel_id }),
        ),
    );
    Ok(Response::ok(()))
}
