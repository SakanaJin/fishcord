//! User avatars and server icons. Same pipeline for both: size cap, sniff, dimension check,
//! then decode + downscale + re-encode (which also strips EXIF/GPS metadata).
use axum::{
    extract::{DefaultBodyLimit, Multipart, Path, State},
    routing::put,
    Router,
};
use sea_orm::{ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, QueryFilter};
use uuid::Uuid;

use super::dtos::{ServerUpdateDto, UserGetDto};
use super::gateway::event;
use crate::{
    auth::AuthUser,
    entities::{server_members, servers, users},
    state::AppState,
    utils::{
        access::{require_member, require_server},
        media,
        perms::Perms,
        upload::read_file,
        Response,
    },
};

const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_INPUT_SIDE: u32 = 4096; // refuse anything bigger before decoding
const OUTPUT_SIDE: u32 = 512;

pub fn user_router() -> Router<AppState> {
    Router::new()
        .route("/me/avatar", put(set_avatar).delete(clear_avatar))
        .layer(DefaultBodyLimit::max(MAX_IMAGE_BYTES + 64 * 1024))
}

pub fn server_router() -> Router<AppState> {
    Router::new()
        .route("/:server_id/icon", put(set_icon).delete(clear_icon))
        .layer(DefaultBodyLimit::max(MAX_IMAGE_BYTES + 64 * 1024))
}

/// Pull the "file" field out of the form and turn it into a safe, re-encoded image.
async fn read_image(mut multipart: Multipart) -> Result<(Vec<u8>, media::Sniffed), Response> {
    let mut raw = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| Response::bad_request("malformed upload"))?
    {
        if field.name() == Some("file") {
            raw = Some(read_file(field, MAX_IMAGE_BYTES).await?);
            break;
        }
    }
    let raw = raw.ok_or(Response::bad_request("missing 'file' field"))?;
    let sniffed = media::sniff_image(&raw).ok_or(Response::bad_request("must be a png, jpeg, gif or webp"))?;
    match media::image_dimensions(&raw) {
        Some((w, h)) if w <= MAX_INPUT_SIDE && h <= MAX_INPUT_SIDE => {}
        _ => return Err(Response::bad_request("image is invalid or too large")),
    }
    // decoding is CPU work, keep it off the async threads
    tokio::task::spawn_blocking(move || media::reencode_image(&raw, &sniffed, OUTPUT_SIDE))
        .await?
        .map_err(|e| {
            tracing::warn!("re-encode failed: {e}");
            Response::bad_request("couldn't read that image")
        })
}

// ---- user avatar ---------------------------------------------------------------------------

async fn announce_user(state: &AppState, user: &users::Model) {
    // tell every server this person is in, so their avatar updates live everywhere
    let server_ids: Vec<Uuid> = match server_members::Entity::find()
        .filter(server_members::Column::UserId.eq(user.id))
        .all(&state.db)
        .await
    {
        Ok(rows) => rows.into_iter().map(|m| m.server_id).collect(),
        Err(e) => {
            tracing::error!("announce_user failed: {e:?}");
            return;
        }
    };
    let payload = event("USER_UPDATE", &UserGetDto::from(user.clone()));
    for sid in server_ids {
        state.gw_v1.dispatch_server(sid, &payload);
    }
}

async fn save_avatar(state: &AppState, user: users::Model, key: Option<String>) -> Result<users::Model, Response> {
    let old = user.avatar_key.clone();
    let mut active: users::ActiveModel = user.into();
    active.avatar_key = Set(key.clone());
    match active.update(&state.db).await {
        Ok(updated) => {
            if let Some(old) = old {
                media::delete(&old).await;
            }
            Ok(updated)
        }
        Err(e) => {
            if let Some(new) = key {
                media::delete(&new).await; // roll back the file we just wrote
            }
            Err(e.into())
        }
    }
}

// PUT /api/v1/users/me/avatar   (multipart, one field named "file")
pub async fn set_avatar(
    State(state): State<AppState>,
    auth: AuthUser,
    multipart: Multipart,
) -> Result<Response<UserGetDto>, Response> {
    let (bytes, kind) = read_image(multipart).await?;
    // a fresh key every time, so clients never see a stale cached avatar
    let key = format!("avatars/{}.{}", Uuid::now_v7(), kind.ext);
    media::store(&key, &bytes).await.map_err(|e| {
        tracing::error!("storing avatar failed: {e}");
        Response::internalerr()
    })?;
    let updated = save_avatar(&state, auth.user, Some(key)).await?;
    announce_user(&state, &updated).await;
    Ok(Response::ok(updated.into()))
}

// DELETE /api/v1/users/me/avatar
pub async fn clear_avatar(State(state): State<AppState>, auth: AuthUser) -> Result<Response<UserGetDto>, Response> {
    let updated = save_avatar(&state, auth.user, None).await?;
    announce_user(&state, &updated).await;
    Ok(Response::ok(updated.into()))
}

// ---- server icon ---------------------------------------------------------------------------

async fn save_icon(state: &AppState, server_id: Uuid, key: Option<String>) -> Result<servers::Model, Response> {
    let server = servers::Entity::find_by_id(server_id)
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    let old = server.icon_key.clone();
    let mut active: servers::ActiveModel = server.into();
    active.icon_key = Set(key.clone());
    match active.update(&state.db).await {
        Ok(updated) => {
            if let Some(old) = old {
                media::delete(&old).await;
            }
            state
                .gw_v1
                .dispatch_server(server_id, &event("SERVER_UPDATE", &ServerUpdateDto::from(updated.clone())));
            Ok(updated)
        }
        Err(e) => {
            if let Some(new) = key {
                media::delete(&new).await;
            }
            Err(e.into())
        }
    }
}

// PUT /api/v1/servers/:server_id/icon
pub async fn set_icon(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(server_id): Path<Uuid>,
    multipart: Multipart,
) -> Result<Response<ServerUpdateDto>, Response> {
    let ctx = require_member(&state.db, server_id, auth.user.id).await?;
    require_server(&ctx, Perms::MANAGE_SERVER)?;
    let (bytes, kind) = read_image(multipart).await?;
    let key = format!("icons/{}.{}", Uuid::now_v7(), kind.ext);
    media::store(&key, &bytes).await.map_err(|e| {
        tracing::error!("storing icon failed: {e}");
        Response::internalerr()
    })?;
    let updated = save_icon(&state, server_id, Some(key)).await?;
    Ok(Response::ok(updated.into()))
}

// DELETE /api/v1/servers/:server_id/icon
pub async fn clear_icon(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(server_id): Path<Uuid>,
) -> Result<Response<ServerUpdateDto>, Response> {
    let ctx = require_member(&state.db, server_id, auth.user.id).await?;
    require_server(&ctx, Perms::MANAGE_SERVER)?;
    let updated = save_icon(&state, server_id, None).await?;
    Ok(Response::ok(updated.into()))
}
