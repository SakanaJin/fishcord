use axum::{
    extract::{Path, State},
    routing::get,
    Router,
};
use itertools::izip;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, LoaderTrait, ModelTrait, PaginatorTrait,
    QueryFilter, QueryOrder,
};
use uuid::Uuid;

use super::dtos::MessageGetDto;
use super::gateway::event;
use crate::{
    auth::AuthUser,
    entities::{attachments, message_reactions, message_role_mentions, message_user_mentions, messages},
    state::AppState,
    utils::{access::channel_access, perms::Perms, Response},
};

const MAX_PINS: u64 = 50;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/:channel_id/pins", get(list))
        .route("/:channel_id/pins/:message_id", axum::routing::put(pin).delete(unpin))
}

// GET /api/v1/channels/:channel_id/pins    (newest message first)
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(channel_id): Path<Uuid>,
) -> Result<Response<Vec<MessageGetDto>>, Response> {
    let acc = channel_access(&state.db, channel_id, auth.user.id).await?;
    acc.require(Perms::READ_MESSAGE_HISTORY)?;
    acc.require_text()?;
    let msgs = messages::Entity::find()
        .filter(messages::Column::ChannelId.eq(channel_id))
        .filter(messages::Column::Pinned.eq(true))
        .order_by_desc(messages::Column::Id)
        .all(&state.db)
        .await?;
    let (atts, reactions, role_mentions, user_mentions) = tokio::try_join!(
        msgs.load_many(attachments::Entity, &state.db),
        msgs.load_many(message_reactions::Entity, &state.db),
        msgs.load_many(message_role_mentions::Entity, &state.db),
        msgs.load_many(message_user_mentions::Entity, &state.db),
    )?;
    let items = izip!(msgs, atts, reactions, role_mentions, user_mentions)
        .map(|row| MessageGetDto::build(row, Some(auth.user.id)))
        .collect();
    Ok(Response::ok(items))
}

async fn set_pinned(
    state: &AppState,
    auth: &AuthUser,
    channel_id: Uuid,
    message_id: Uuid,
    pinned: bool,
) -> Result<(), Response> {
    let acc = channel_access(&state.db, channel_id, auth.user.id).await?;
    acc.require(Perms::MANAGE_MESSAGES)?;
    acc.require_text()?;
    let message = messages::Entity::find_by_id(message_id)
        .filter(messages::Column::ChannelId.eq(channel_id))
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    if message.pinned == pinned {
        return Ok(()); // already in that state: nothing to do, no duplicate event
    }
    if pinned {
        let count = messages::Entity::find()
            .filter(messages::Column::ChannelId.eq(channel_id))
            .filter(messages::Column::Pinned.eq(true))
            .count(&state.db)
            .await?;
        if count >= MAX_PINS {
            return Err(Response::bad_request("this channel has reached its pin limit"));
        }
    }
    let mut active: messages::ActiveModel = message.into();
    active.pinned = Set(pinned);
    let updated = active.update(&state.db).await?;

    // clients just treat this as an edit of the message (the `pinned` flag changed)
    let (atts, reactions, role_mentions, user_mentions) = tokio::try_join!(
        updated.find_related(attachments::Entity).all(&state.db),
        updated.find_related(message_reactions::Entity).all(&state.db),
        updated.find_related(message_role_mentions::Entity).all(&state.db),
        updated.find_related(message_user_mentions::Entity).all(&state.db),
    )?;
    let dto = MessageGetDto::from((updated, atts, reactions, role_mentions, user_mentions));
    state
        .gw_v1
        .dispatch_channel(&state.db, acc.server_id, channel_id, &event("MESSAGE_UPDATE", &dto))
        .await;
    Ok(())
}

// PUT /api/v1/channels/:channel_id/pins/:message_id
pub async fn pin(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((channel_id, message_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, Response> {
    set_pinned(&state, &auth, channel_id, message_id, true).await?;
    Ok(Response::ok(()))
}

// DELETE /api/v1/channels/:channel_id/pins/:message_id
pub async fn unpin(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((channel_id, message_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, Response> {
    set_pinned(&state, &auth, channel_id, message_id, false).await?;
    Ok(Response::ok(()))
}
