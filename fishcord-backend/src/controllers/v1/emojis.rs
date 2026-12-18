use axum::{
    extract::{DefaultBodyLimit, Multipart, Path, State},
    routing::{get, patch},
    Json, Router,
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, SqlErr,
};
use serde_json::json;
use uuid::Uuid;

use super::dtos::{EmojiGetDto, EmojiUpdateDto};
use super::gateway::event;
use crate::{
    auth::AuthUser,
    entities::{emojis, message_reactions},
    state::AppState,
    utils::{
        access::{require_member, require_server},
        emoji::valid_emoji_name,
        media,
        perms::Perms,
        upload::{read_file, read_text},
        Response,
    },
};

const MAX_EMOJI_BYTES: usize = 256 * 1024;
const MAX_EMOJI_SIDE: u32 = 512;
const MAX_EMOJIS_PER_SERVER: u64 = 50;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/:server_id/emojis", get(list).post(create))
        .route("/:server_id/emojis/:emoji_id", patch(rename).delete(remove))
        .layer(DefaultBodyLimit::max(MAX_EMOJI_BYTES + 64 * 1024))
}

fn name_taken() -> Response {
    Response::bad_form_field("name", "an emoji with that name already exists")
}

// GET /api/v1/servers/:server_id/emojis
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(server_id): Path<Uuid>,
) -> Result<Response<Vec<EmojiGetDto>>, Response> {
    require_member(&state.db, server_id, auth.user.id).await?;
    let rows = emojis::Entity::find()
        .filter(emojis::Column::ServerId.eq(server_id))
        .order_by_asc(emojis::Column::Name)
        .all(&state.db)
        .await?;
    Ok(Response::ok(rows.into_iter().map(Into::into).collect()))
}

// POST /api/v1/servers/:server_id/emojis   (multipart: "name" text field + "file")
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(server_id): Path<Uuid>,
    mut multipart: Multipart,
) -> Result<Response<EmojiGetDto>, Response> {
    let ctx = require_member(&state.db, server_id, auth.user.id).await?;
    require_server(&ctx, Perms::MANAGE_EMOJIS)?;

    let existing = emojis::Entity::find()
        .filter(emojis::Column::ServerId.eq(server_id))
        .count(&state.db)
        .await?;
    if existing >= MAX_EMOJIS_PER_SERVER {
        return Err(Response::bad_request("this server has reached its emoji limit"));
    }

    let mut name: Option<String> = None;
    let mut bytes: Option<Vec<u8>> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| Response::bad_request("malformed upload"))?
    {
        match field.name() {
            Some("name") => name = Some(read_text(field).await?.trim().to_string()),
            Some("file") => bytes = Some(read_file(field, MAX_EMOJI_BYTES).await?),
            _ => {}
        }
    }
    let name = name.ok_or(Response::bad_form_field("name", "required"))?;
    let bytes = bytes.ok_or(Response::bad_request("missing 'file' field"))?;
    if !valid_emoji_name(&name) {
        return Err(Response::bad_form_field("name", "2-32 characters: letters, digits, underscore"));
    }

    let sniffed = media::sniff_image(&bytes).ok_or(Response::bad_request("emoji must be a png, jpeg, gif or webp"))?;
    match media::image_dimensions(&bytes) {
        Some((w, h)) if w <= MAX_EMOJI_SIDE && h <= MAX_EMOJI_SIDE => {}
        _ => return Err(Response::bad_request("emoji must be at most 512x512")),
    }

    let id = Uuid::now_v7();
    let key = format!("emojis/{id}.{}", sniffed.ext);
    media::store(&key, &bytes).await.map_err(|e| {
        tracing::error!("storing emoji failed: {e}");
        Response::internalerr()
    })?;

    let inserted = emojis::ActiveModel {
        id: Set(id),
        server_id: Set(server_id),
        name: Set(name),
        storage_key: Set(key.clone()),
        animated: Set(sniffed.mime == "image/gif"),
        created_by: Set(Some(auth.user.id)),
        ..Default::default()
    }
    .insert(&state.db)
    .await;

    match inserted {
        Ok(model) => {
            let dto = EmojiGetDto::from(model);
            state.gw_v1.dispatch_server(server_id, &event("EMOJI_CREATE", &dto));
            Ok(Response::ok(dto))
        }
        Err(e) => {
            media::delete(&key).await;
            if matches!(e.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) {
                return Err(name_taken());
            }
            Err(e.into())
        }
    }
}

// PATCH /api/v1/servers/:server_id/emojis/:emoji_id   {"name": "..."}
pub async fn rename(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((server_id, emoji_id)): Path<(Uuid, Uuid)>,
    Json(dto): Json<EmojiUpdateDto>,
) -> Result<Response<EmojiGetDto>, Response> {
    let ctx = require_member(&state.db, server_id, auth.user.id).await?;
    require_server(&ctx, Perms::MANAGE_EMOJIS)?;
    let name = dto.name.trim().to_string();
    if !valid_emoji_name(&name) {
        return Err(Response::bad_form_field("name", "2-32 characters: letters, digits, underscore"));
    }
    let emoji = emojis::Entity::find_by_id(emoji_id)
        .filter(emojis::Column::ServerId.eq(server_id))
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    let mut active: emojis::ActiveModel = emoji.into();
    active.name = Set(name);
    let updated = match active.update(&state.db).await {
        Ok(m) => m,
        Err(e) if matches!(e.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) => return Err(name_taken()),
        Err(e) => return Err(e.into()),
    };
    let dto = EmojiGetDto::from(updated);
    state.gw_v1.dispatch_server(server_id, &event("EMOJI_UPDATE", &dto));
    Ok(Response::ok(dto))
}

// DELETE /api/v1/servers/:server_id/emojis/:emoji_id
pub async fn remove(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((server_id, emoji_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, Response> {
    let ctx = require_member(&state.db, server_id, auth.user.id).await?;
    require_server(&ctx, Perms::MANAGE_EMOJIS)?;
    let emoji = emojis::Entity::find_by_id(emoji_id)
        .filter(emojis::Column::ServerId.eq(server_id))
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    emojis::Entity::delete_by_id(emoji.id).exec(&state.db).await?;
    media::delete(&emoji.storage_key).await;
    // reactions that point at it would render as a broken image, so drop them
    message_reactions::Entity::delete_many()
        .filter(message_reactions::Column::Emoji.eq(format!("custom:{}", emoji.id)))
        .exec(&state.db)
        .await?;
    state
        .gw_v1
        .dispatch_server(server_id, &event("EMOJI_DELETE", &json!({ "server_id": server_id, "id": emoji.id })));
    Ok(Response::ok(()))
}
