//! Voice via LiveKit. Your backend never touches audio: it (1) hands out short-lived join tokens
//! after checking CONNECT_VOICE, and (2) listens to LiveKit's webhooks to know who is in which
//! voice channel, which it then pushes to clients over the gateway.
use std::{
    collections::HashMap,
    time::{SystemTime, UNIX_EPOCH},
};

use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{header::AUTHORIZATION, HeaderMap, StatusCode},
    routing::{get, post},
    Router,
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde_json::json;
use uuid::Uuid;

use super::gateway::event;
use super::dtos::VoiceTokenDto;
use crate::{
    auth::AuthUser,
    entities::{channels, server_members},
    state::AppState,
    utils::{
        access::{channel_access, effective, require_member, server_overwrites},
        perms::Perms,
        voice, Response,
    },
};

const TOKEN_TTL_SECS: u64 = 6 * 60 * 60;

/// nest at "/channels"
pub fn channel_router() -> Router<AppState> {
    Router::new().route("/:channel_id/voice-token", post(token))
}

/// nest at "/servers"
pub fn server_router() -> Router<AppState> {
    Router::new().route("/:server_id/voice-states", get(voice_states))
}

/// nest at "/voice"   (LiveKit calls this: POST /api/v1/voice/webhook)
pub fn webhook_router() -> Router<AppState> {
    Router::new().route("/webhook", post(webhook))
}

// POST /api/v1/channels/:channel_id/voice-token
pub async fn token(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(channel_id): Path<Uuid>,
) -> Result<Response<VoiceTokenDto>, Response> {
    let acc = channel_access(&state.db, channel_id, auth.user.id).await?;
    if acc.kind != "voice" {
        return Err(Response::bad_request("not a voice channel"));
    }
    acc.require(Perms::CONNECT_VOICE)?;
    let Some(cfg) = voice::config() else {
        let mut r: Response = Response::new(StatusCode::SERVICE_UNAVAILABLE);
        r.add_error("voice chat isn't configured on this server");
        return Err(r);
    };

    // show the per-server nickname in the call, falling back to the global name
    let nickname = match acc.server_id {
        Some(sid) => server_members::Entity::find_by_id((sid, auth.user.id))
            .one(&state.db)
            .await?
            .and_then(|m| m.nickname),
        None => None,
    };
    let name = nickname
        .or_else(|| auth.user.display_name.clone())
        .unwrap_or_else(|| auth.user.username.clone());

    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let jwt = voice::mint_token(
        cfg,
        &auth.user.id.to_string(),
        &name,
        &channel_id.to_string(),
        now.saturating_sub(10), // tolerate a little clock skew between us and LiveKit
        TOKEN_TTL_SECS,
    )
    .map_err(|e| {
        tracing::error!("minting livekit token failed: {e}");
        Response::internalerr()
    })?;
    Ok(Response::ok(VoiceTokenDto { url: cfg.url.clone(), token: jwt, room: channel_id }))
}

// GET /api/v1/servers/:server_id/voice-states   -> { "<voice channel id>": ["<user id>", ...] }
// Only voice channels the caller can see. Live changes arrive as VOICE_STATE_UPDATE events.
pub async fn voice_states(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(server_id): Path<Uuid>,
) -> Result<Response<HashMap<Uuid, Vec<Uuid>>>, Response> {
    let ctx = require_member(&state.db, server_id, auth.user.id).await?;
    let voice_channels = channels::Entity::find()
        .filter(channels::Column::ServerId.eq(server_id))
        .filter(channels::Column::Kind.eq("voice"))
        .all(&state.db)
        .await?;
    let ows = server_overwrites(&state.db, server_id).await?;
    let visible: Vec<Uuid> = voice_channels
        .into_iter()
        .filter(|c| {
            effective(&ctx, auth.user.id, ows.iter().filter(|o| o.channel_id == c.id)).contains(Perms::VIEW_CHANNEL)
        })
        .map(|c| c.id)
        .collect();
    Ok(Response::ok(state.gw_v1.voice_snapshot(&visible)))
}

async fn set_voice(state: &AppState, channel_id: Uuid, user_id: Uuid, connected: bool) {
    // only trust rooms that really are voice channels of ours
    let channel = match channels::Entity::find_by_id(channel_id).one(&state.db).await {
        Ok(Some(c)) if c.kind == "voice" => c,
        Ok(_) => return,
        Err(e) => {
            tracing::error!("voice webhook: channel lookup failed: {e:?}");
            return;
        }
    };
    let Some(server_id) = channel.server_id else { return };
    let changed = if connected {
        state.gw_v1.voice_join(channel_id, user_id)
    } else {
        state.gw_v1.voice_leave(channel_id, user_id)
    };
    if !changed {
        return;
    }
    let payload = event(
        "VOICE_STATE_UPDATE",
        &json!({ "server_id": server_id, "channel_id": channel_id, "user_id": user_id, "connected": connected }),
    );
    state.gw_v1.dispatch_channel(&state.db, server_id, channel_id, &payload).await;
}

// POST /api/v1/voice/webhook   (called by LiveKit, not by clients)
//
// LiveKit sends `Content-Type: application/webhook+json` and signs the body, so this takes the raw
// bytes (a `Json<..>` extractor would reject the content type) and verifies the signature first.
pub async fn webhook(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> StatusCode {
    let Some(cfg) = voice::config() else { return StatusCode::SERVICE_UNAVAILABLE };
    let signed = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map_or(false, |h| voice::verify_webhook(cfg, h, &body));
    if !signed {
        return StatusCode::UNAUTHORIZED;
    }
    let Ok(ev) = serde_json::from_slice::<voice::WebhookEvent>(&body) else {
        return StatusCode::BAD_REQUEST;
    };
    let channel_id = ev.room.as_ref().and_then(|r| Uuid::parse_str(&r.name).ok());
    let user_id = ev.participant.as_ref().and_then(|p| Uuid::parse_str(&p.identity).ok());

    match (ev.event.as_str(), channel_id, user_id) {
        ("participant_joined", Some(c), Some(u)) => set_voice(&state, c, u, true).await,
        ("participant_left", Some(c), Some(u)) => set_voice(&state, c, u, false).await,
        // the room closed (e.g. LiveKit restarted): everyone in it is gone
        ("room_finished", Some(c), _) => {
            for u in state.gw_v1.voice_members(c) {
                set_voice(&state, c, u, false).await;
            }
        }
        _ => {}
    }
    StatusCode::OK
}
