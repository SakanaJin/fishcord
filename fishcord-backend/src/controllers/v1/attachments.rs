use axum::{
    extract::{DefaultBodyLimit, Multipart, Path, State},
    routing::{delete as del, post},
    Router,
};
use sea_orm::{ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::dtos::AttachmentGetDto;
use crate::{
    auth::AuthUser,
    entities::attachments,
    state::AppState,
    utils::{
        access::channel_access,
        media,
        perms::Perms,
        upload::read_file,
        Response,
    },
};

const MAX_FILE_BYTES: usize = 25 * 1024 * 1024;
const MAX_IMAGE_SIDE: u32 = 8192;
/// Uploads that were never attached to a message. Stops someone filling the disk with strays.
const MAX_PENDING: u64 = 20;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/:channel_id/attachments",
            // axum's default body limit is 2 MB, so raise it for this route only
            post(upload).layer(DefaultBodyLimit::max(MAX_FILE_BYTES + 64 * 1024)),
        )
        .route("/:channel_id/attachments/:attachment_id", del(discard))
}

// POST /api/v1/channels/:channel_id/attachments   (multipart, one field named "file")
//
// Step 1 of sending a file: upload it, get back an attachment id, then include that id in
// `attachment_ids` when you POST the message. The row stays unattached (message_id = NULL)
// until the message claims it.
pub async fn upload(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(channel_id): Path<Uuid>,
    mut multipart: Multipart,
) -> Result<Response<AttachmentGetDto>, Response> {
    let acc = channel_access(&state.db, channel_id, auth.user.id).await?;
    acc.require(Perms::SEND_MESSAGES)?;
    acc.require(Perms::ATTACH_FILES)?;
    acc.require_text()?;

    let pending = attachments::Entity::find()
        .filter(attachments::Column::UploaderId.eq(auth.user.id))
        .filter(attachments::Column::MessageId.is_null())
        .count(&state.db)
        .await?;
    if pending >= MAX_PENDING {
        return Err(Response::bad_request("too many unsent uploads; send your message or remove some"));
    }

    let mut found: Option<(String, Vec<u8>)> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| Response::bad_request("malformed upload"))?
    {
        if field.name() == Some("file") {
            let filename = media::sanitize_filename(field.file_name().unwrap_or("file"));
            let bytes = read_file(field, MAX_FILE_BYTES).await?;
            found = Some((filename, bytes));
            break;
        }
    }
    let (filename, bytes) = found.ok_or(Response::bad_request("missing 'file' field"))?;

    // trust the bytes, not the filename or the Content-Type the client sent
    let sniffed = media::sniff(&bytes).ok_or(Response::bad_request("unsupported file type"))?;
    let dims = if sniffed.is_image() {
        match media::image_dimensions(&bytes) {
            Some((w, h)) if w <= MAX_IMAGE_SIDE && h <= MAX_IMAGE_SIDE => Some((w, h)),
            _ => return Err(Response::bad_request("image is invalid or too large")),
        }
    } else {
        None
    };

    let id = Uuid::now_v7();
    let key = format!("attachments/{id}.{}", sniffed.ext);
    media::store(&key, &bytes).await.map_err(|e| {
        tracing::error!("storing attachment failed: {e}");
        Response::internalerr()
    })?;

    let inserted = attachments::ActiveModel {
        id: Set(id),
        uploader_id: Set(Some(auth.user.id)),
        message_id: Set(None),
        storage_key: Set(key.clone()),
        thumbnail_key: Set(None), // thumbnails: later
        filename: Set(filename),
        content_type: Set(sniffed.mime.to_string()),
        size_bytes: Set(bytes.len() as i64),
        sha256: Set(Some(Sha256::digest(&bytes).to_vec())),
        width: Set(dims.map(|d| d.0 as i32)),
        height: Set(dims.map(|d| d.1 as i32)),
        ..Default::default()
    }
    .insert(&state.db)
    .await;

    match inserted {
        Ok(model) => Ok(Response::ok(model.into())),
        Err(e) => {
            media::delete(&key).await; // don't leave a file with no row
            Err(e.into())
        }
    }
}

// DELETE /api/v1/channels/:channel_id/attachments/:attachment_id
// Remove an upload you haven't sent yet (the "x" on a pending file in the composer).
pub async fn discard(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((_channel_id, attachment_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, Response> {
    let att = attachments::Entity::find_by_id(attachment_id)
        .filter(attachments::Column::UploaderId.eq(auth.user.id))
        .filter(attachments::Column::MessageId.is_null())
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    attachments::Entity::delete_by_id(att.id).exec(&state.db).await?;
    media::delete(&att.storage_key).await;
    Ok(Response::ok(()))
}
