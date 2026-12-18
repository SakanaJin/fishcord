use axum::{
    extract::{Path, State},
    routing::{delete as del, put},
    Router,
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, QueryFilter, QuerySelect, SqlErr,
};
use serde_json::json;
use uuid::Uuid;

use super::gateway::event;
use crate::{
    auth::AuthUser,
    entities::{emojis, message_reactions, messages},
    state::AppState,
    utils::{
        access::{channel_access, require_member, ChannelAccess},
        emoji::{parse_reaction_emoji, ReactionEmoji},
        perms::Perms,
        Response,
    },
};

/// Same limit Discord uses: stops one message collecting hundreds of different emoji.
const MAX_DISTINCT_EMOJI: usize = 20;

pub fn router() -> Router<AppState> {
    Router::new()
        // :emoji is URL-encoded unicode ("%F0%9F%91%8D") or "custom:<uuid>"
        .route("/:channel_id/messages/:message_id/reactions/:emoji", put(add).delete(remove_own))
        .route("/:channel_id/messages/:message_id/reactions/:emoji/:user_id", del(remove_user))
}

/// Canonical string stored in the DB, plus the custom emoji id if it is one.
fn normalize(raw: &str) -> Result<(String, Option<Uuid>), Response> {
    match parse_reaction_emoji(raw) {
        Some(ReactionEmoji::Unicode(s)) => Ok((s, None)),
        Some(ReactionEmoji::Custom(id)) => Ok((format!("custom:{id}"), Some(id))),
        None => Err(Response::bad_request("not a valid emoji")),
    }
}

async fn ensure_message_in_channel(state: &AppState, channel_id: Uuid, message_id: Uuid) -> Result<(), Response> {
    messages::Entity::find_by_id(message_id)
        .filter(messages::Column::ChannelId.eq(channel_id))
        .one(&state.db)
        .await?
        .map(|_| ())
        .ok_or(Response::notfound())
}

async fn announce(state: &AppState, acc: &ChannelAccess, t: &str, channel_id: Uuid, message_id: Uuid, user_id: Uuid, emoji: &str) {
    let payload = event(
        t,
        &json!({ "channel_id": channel_id, "message_id": message_id, "user_id": user_id, "emoji": emoji }),
    );
    state.gw_v1.dispatch_channel(&state.db, acc.server_id, channel_id, &payload).await;
}

// PUT /api/v1/channels/:channel_id/messages/:message_id/reactions/:emoji
pub async fn add(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((channel_id, message_id, raw)): Path<(Uuid, Uuid, String)>,
) -> Result<Response, Response> {
    let acc = channel_access(&state.db, channel_id, auth.user.id).await?;
    acc.require(Perms::READ_MESSAGE_HISTORY)?;
    acc.require(Perms::ADD_REACTIONS)?;
    let (emoji, custom_id) = normalize(&raw)?;
    ensure_message_in_channel(&state, channel_id, message_id).await?;

    // a custom emoji can be used anywhere, as long as you're a member of the server it belongs to
    if let Some(eid) = custom_id {
        let e = emojis::Entity::find_by_id(eid)
            .one(&state.db)
            .await?
            .ok_or(Response::bad_request("unknown emoji"))?;
        require_member(&state.db, e.server_id, auth.user.id)
            .await
            .map_err(|_| Response::bad_request("you can't use that emoji"))?;
    }

    let existing: Vec<String> = message_reactions::Entity::find()
        .select_only()
        .column(message_reactions::Column::Emoji)
        .distinct()
        .filter(message_reactions::Column::MessageId.eq(message_id))
        .into_tuple::<String>()
        .all(&state.db)
        .await?;
    if !existing.contains(&emoji) && existing.len() >= MAX_DISTINCT_EMOJI {
        return Err(Response::bad_request("this message has too many different reactions"));
    }

    let active = message_reactions::ActiveModel {
        message_id: Set(message_id),
        user_id: Set(auth.user.id),
        emoji: Set(emoji.clone()),
        ..Default::default()
    };
    match active.insert(&state.db).await {
        Ok(_) => {}
        // already reacted with this emoji: nothing to do, and no duplicate event
        Err(e) if matches!(e.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) => {
            return Ok(Response::ok(()));
        }
        Err(e) => return Err(e.into()),
    }
    announce(&state, &acc, "REACTION_ADD", channel_id, message_id, auth.user.id, &emoji).await;
    Ok(Response::ok(()))
}

async fn remove(
    state: &AppState,
    acc: &ChannelAccess,
    channel_id: Uuid,
    message_id: Uuid,
    user_id: Uuid,
    emoji: String,
) -> Result<(), Response> {
    ensure_message_in_channel(state, channel_id, message_id).await?;
    let res = message_reactions::Entity::delete_many()
        .filter(message_reactions::Column::MessageId.eq(message_id))
        .filter(message_reactions::Column::UserId.eq(user_id))
        .filter(message_reactions::Column::Emoji.eq(emoji.clone()))
        .exec(&state.db)
        .await?;
    if res.rows_affected > 0 {
        announce(state, acc, "REACTION_REMOVE", channel_id, message_id, user_id, &emoji).await;
    }
    Ok(())
}

// DELETE /api/v1/channels/:channel_id/messages/:message_id/reactions/:emoji
pub async fn remove_own(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((channel_id, message_id, raw)): Path<(Uuid, Uuid, String)>,
) -> Result<Response, Response> {
    let acc = channel_access(&state.db, channel_id, auth.user.id).await?;
    let (emoji, _) = normalize(&raw)?;
    remove(&state, &acc, channel_id, message_id, auth.user.id, emoji).await?;
    Ok(Response::ok(()))
}

// DELETE .../reactions/:emoji/:user_id   (moderators clearing someone else's reaction)
pub async fn remove_user(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((channel_id, message_id, raw, target_id)): Path<(Uuid, Uuid, String, Uuid)>,
) -> Result<Response, Response> {
    let acc = channel_access(&state.db, channel_id, auth.user.id).await?;
    acc.require(Perms::MANAGE_MESSAGES)?;
    let (emoji, _) = normalize(&raw)?;
    remove(&state, &acc, channel_id, message_id, target_id, emoji).await?;
    Ok(Response::ok(()))
}
