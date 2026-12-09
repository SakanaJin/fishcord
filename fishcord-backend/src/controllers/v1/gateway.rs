//! WebSocket gateway: ONE socket per client session, opened at app launch.
//!
//! The connection itself knows nothing about servers or permissions. It is just a mailbox
//! (an mpsc queue) registered in `Gateway`. HTTP handlers save something, work out who should
//! hear about it, and call `gateway.send_to_users(..)` / `dispatch_channel(..)`.
//!
//! Frames (JSON text):
//!   server -> {"op":"hello","d":{"heartbeat_interval_ms":30000}}
//!   client -> {"op":"identify","token":"<session token>"}        (must be first, within 10s)
//!   server -> {"op":"ready","d":{"user":..,"servers":[..],"read_states":[..]}}
//!   client -> {"op":"heartbeat"}      server -> {"op":"heartbeat_ack"}
//!   client -> {"op":"typing","channel_id":".."}
//!   server -> {"op":"dispatch","t":"MESSAGE_CREATE","d":{..}}     (all pushed events look like this)

use std::{collections::HashSet, sync::Arc, time::Duration};

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    response::Response as Res,
};
use dashmap::DashMap;
use futures_util::{stream::SplitStream, SinkExt, StreamExt};
use sea_orm::{ColumnTrait, DatabaseConnection, DbErr, EntityTrait, QueryFilter};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::{mpsc, Notify};
use uuid::Uuid;

use super::dtos::UserGetDto;
use crate::{
    auth::{authenticate, AuthUser},
    entities::{read_states, server_members, servers, users},
    state::AppState,
    utils::{
        access::{channel_access, users_who_can_view},
        perms::Perms,
    },
};

const HEARTBEAT_MS: u64 = 30_000;
const QUEUE_SIZE: usize = 256;

/// Build a pushed event: {"op":"dispatch","t":"MESSAGE_CREATE","d":{..}}.
/// Serialize ONCE, then send the same string to every recipient.
pub fn event<T: Serialize>(t: &str, d: &T) -> String {
    json!({ "op": "dispatch", "t": t, "d": d }).to_string()
}

// ---------------------------------------------------------------------------------------------
// The registry
// ---------------------------------------------------------------------------------------------

struct Conn {
    user_id: Uuid,
    session_id: Option<Uuid>,       // None for bots (they have no session row)
    tx: mpsc::Sender<String>,       // the mailbox
    servers: HashSet<Uuid>,         // which servers this connection listens to
    shutdown: Arc<Notify>,          // poke this to make the connection task exit
}

#[derive(Default)]
struct Inner {
    conns: DashMap<Uuid, Conn>,                // conn_id -> connection
    by_user: DashMap<Uuid, HashSet<Uuid>>,     // user_id -> conn_ids (one user, many devices)
    by_server: DashMap<Uuid, HashSet<Uuid>>,   // server_id -> conn_ids
}

#[derive(Clone, Default)]
pub struct Gateway {
    inner: Arc<Inner>,
}

// A rule for every method below: never hold a DashMap guard (the `Ref` you get from .get())
// across an `.await`, and never call another map operation while holding one. Copy the ids
// out first, drop the guard, then act. That is the classic way to deadlock a DashMap.
impl Gateway {
    pub fn register(
        &self,
        user_id: Uuid,
        session_id: Option<Uuid>,
        tx: mpsc::Sender<String>,
        servers: &[Uuid],
        shutdown: Arc<Notify>,
    ) -> Uuid {
        let conn_id = Uuid::now_v7();
        self.inner.conns.insert(
            conn_id,
            Conn {
                user_id,
                session_id,
                tx,
                servers: servers.iter().copied().collect(),
                shutdown,
            },
        );
        self.inner.by_user.entry(user_id).or_default().insert(conn_id);
        for s in servers {
            self.inner.by_server.entry(*s).or_default().insert(conn_id);
        }
        conn_id
    }

    pub fn unregister(&self, conn_id: Uuid) {
        let Some((_, conn)) = self.inner.conns.remove(&conn_id) else { return };

        if let Some(mut set) = self.inner.by_user.get_mut(&conn.user_id) {
            set.remove(&conn_id);
        }
        self.inner.by_user.remove_if(&conn.user_id, |_, s| s.is_empty());

        for server_id in conn.servers {
            if let Some(mut set) = self.inner.by_server.get_mut(&server_id) {
                set.remove(&conn_id);
            }
            self.inner.by_server.remove_if(&server_id, |_, s| s.is_empty());
        }
    }

    fn conn_ids_of_user(&self, user_id: Uuid) -> Vec<Uuid> {
        self.inner
            .by_user
            .get(&user_id)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default()
    }

    fn conn_ids_in_server(&self, server_id: Uuid) -> Vec<Uuid> {
        self.inner
            .by_server
            .get(&server_id)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Call after someone joins a server (invite redeemed, server created): all of that
    /// user's open connections start receiving the server's events.
    pub fn subscribe_user(&self, user_id: Uuid, server_id: Uuid) {
        for conn_id in self.conn_ids_of_user(user_id) {
            if let Some(mut c) = self.inner.conns.get_mut(&conn_id) {
                c.servers.insert(server_id);
            }
            self.inner.by_server.entry(server_id).or_default().insert(conn_id);
        }
    }

    /// Call after someone leaves, is kicked, or is banned.
    pub fn unsubscribe_user(&self, user_id: Uuid, server_id: Uuid) {
        for conn_id in self.conn_ids_of_user(user_id) {
            if let Some(mut c) = self.inner.conns.get_mut(&conn_id) {
                c.servers.remove(&server_id);
            }
            if let Some(mut set) = self.inner.by_server.get_mut(&server_id) {
                set.remove(&conn_id);
            }
        }
        self.inner.by_server.remove_if(&server_id, |_, s| s.is_empty());
    }

    /// Call after a server is deleted.
    pub fn drop_server(&self, server_id: Uuid) {
        if let Some((_, conn_ids)) = self.inner.by_server.remove(&server_id) {
            for conn_id in conn_ids {
                if let Some(mut c) = self.inner.conns.get_mut(&conn_id) {
                    c.servers.remove(&server_id);
                }
            }
        }
    }

    // ---- sending -------------------------------------------------------------------------

    fn send_conn(&self, conn_id: Uuid, payload: &str) {
        if let Some(c) = self.inner.conns.get(&conn_id) {
            // try_send never waits. If the client's queue is full it is too slow; drop the event.
            if c.tx.try_send(payload.to_owned()).is_err() {
                tracing::warn!("gateway: dropped event for slow/closed connection {conn_id}");
            }
        }
    }

    /// To every device of one user (DMs, friend requests, read-state sync, "you were removed").
    pub fn send_to_user(&self, user_id: Uuid, payload: &str) {
        for conn_id in self.conn_ids_of_user(user_id) {
            self.send_conn(conn_id, payload);
        }
    }

    pub fn send_to_users(&self, users: &[Uuid], payload: &str) {
        for u in users {
            self.send_to_user(*u, payload);
        }
    }

    /// To everyone listening to a server. Only for events every member may see
    /// (member joined, role changed, server renamed). Channel events use `dispatch_channel`.
    pub fn dispatch_server(&self, server_id: Uuid, payload: &str) {
        for conn_id in self.conn_ids_in_server(server_id) {
            self.send_conn(conn_id, payload);
        }
    }

    /// Distinct users currently connected and subscribed to a server.
    fn connected_users(&self, server_id: Uuid) -> Vec<Uuid> {
        let mut users = HashSet::new();
        for conn_id in self.conn_ids_in_server(server_id) {
            if let Some(c) = self.inner.conns.get(&conn_id) {
                users.insert(c.user_id);
            }
        }
        users.into_iter().collect()
    }

    /// The permission-aware send: only connected members who can VIEW_CHANNEL get it.
    /// This is where hidden channels are enforced for live events.
    pub async fn dispatch_channel(
        &self,
        db: &DatabaseConnection,
        server_id: Uuid,
        channel_id: Uuid,
        payload: &str,
    ) {
        let candidates = self.connected_users(server_id);
        if candidates.is_empty() {
            return;
        }
        match users_who_can_view(db, server_id, channel_id, &candidates).await {
            Ok(viewers) => self.send_to_users(&viewers, payload),
            Err(e) => tracing::error!("dispatch_channel: permission lookup failed: {e:?}"),
        }
    }

    // ---- revoking sessions -----------------------------------------------------------------

    /// Call right after deleting a session row (logout), so its open socket dies too.
    pub fn disconnect_session(&self, session_id: Uuid) {
        let to_kill: Vec<Arc<Notify>> = self
            .inner
            .conns
            .iter()
            .filter(|c| c.session_id == Some(session_id))
            .map(|c| c.shutdown.clone())
            .collect();
        for n in to_kill {
            n.notify_one();
        }
    }

    /// "Log out other devices", password change, ban: kill every socket of a user except `keep`.
    pub fn disconnect_user_except(&self, user_id: Uuid, keep: Option<Uuid>) {
        let to_kill: Vec<Arc<Notify>> = self
            .inner
            .conns
            .iter()
            .filter(|c| c.user_id == user_id && (keep.is_none() || c.session_id != keep))
            .map(|c| c.shutdown.clone())
            .collect();
        for n in to_kill {
            n.notify_one();
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Messages from the client
// ---------------------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum ClientMessage {
    Identify { token: String },
    Heartbeat,
    Typing { channel_id: Uuid },
}

// GET /gateway (upgrade). No auth here: a browser/webview WebSocket can't set an
// Authorization header, so the client proves who it is with the first frame (identify).
pub async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AppState>) -> Res {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn wait_for_identify(stream: &mut SplitStream<WebSocket>, state: &AppState) -> Option<AuthUser> {
    while let Some(Ok(frame)) = stream.next().await {
        if let Message::Text(text) = frame {
            if let Ok(ClientMessage::Identify { token }) = serde_json::from_str::<ClientMessage>(&text) {
                return authenticate(&state.db, &token).await.ok();
            }
        }
    }
    None
}

async fn handle_socket(socket: WebSocket, state: AppState) {
    let (mut sink, mut stream) = socket.split();

    // 1. hello
    let hello = json!({ "op": "hello", "d": { "heartbeat_interval_ms": HEARTBEAT_MS } }).to_string();
    if sink.send(Message::Text(hello)).await.is_err() {
        return;
    }

    // 2. identify (10 second window, otherwise hang up)
    let identified = tokio::time::timeout(Duration::from_secs(10), wait_for_identify(&mut stream, &state)).await;
    let Ok(Some(auth_user)) = identified else {
        let _ = sink.send(Message::Close(None)).await;
        return;
    };

    // 3. ready: initial snapshot
    let (ready, server_ids) = match build_ready(&state.db, auth_user.user.id).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("gateway: building ready failed: {e:?}");
            return;
        }
    };
    if sink.send(Message::Text(ready)).await.is_err() {
        return;
    }

    // 4. register the mailbox
    let (tx, mut rx) = mpsc::channel::<String>(QUEUE_SIZE);
    let shutdown = Arc::new(Notify::new());
    let conn_id = state
        .gw_v1
        .register(auth_user.user.id, auth_user.session_id, tx.clone(), &server_ids, shutdown.clone());

    // 5. writer task: mailbox -> socket
    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if sink.send(Message::Text(msg)).await.is_err() {
                break;
            }
        }
    });

    // 6. reader loop: socket -> dispatch by message type
    let idle = Duration::from_millis(HEARTBEAT_MS * 2); // no frames for this long = dead connection
    loop {
        let frame = tokio::select! {
            _ = shutdown.notified() => break,                       // session revoked
            f = tokio::time::timeout(idle, stream.next()) => f,
        };
        match frame {
            Ok(Some(Ok(Message::Text(text)))) => {
                if let Ok(msg) = serde_json::from_str::<ClientMessage>(&text) {
                    dispatch(msg, &state, &auth_user, &tx).await;
                }
            }
            Ok(Some(Ok(Message::Close(_)))) | Ok(None) | Ok(Some(Err(_))) | Err(_) => break,
            Ok(Some(Ok(_))) => {} // ping / pong / binary: ignore, don't disconnect
        }
    }

    // 7. cleanup
    state.gw_v1.unregister(conn_id);
    writer.abort();
}

// Same shape as the thread example: match on the type, hand off to one function per type.
async fn dispatch(msg: ClientMessage, state: &AppState, auth: &AuthUser, tx: &mpsc::Sender<String>) {
    match msg {
        ClientMessage::Heartbeat => on_heartbeat(tx),
        ClientMessage::Typing { channel_id } => on_typing(state, auth, channel_id).await,
        ClientMessage::Identify { .. } => {} // already identified; ignore repeats
    }
}

fn on_heartbeat(tx: &mpsc::Sender<String>) {
    let _ = tx.try_send(json!({ "op": "heartbeat_ack" }).to_string());
}

async fn on_typing(state: &AppState, auth_user: &AuthUser, channel_id: Uuid) {
    // can_view + can_send, resolved with the same permission code the HTTP handlers use
    let Ok(acc) = channel_access(&state.db, channel_id, auth_user.user.id).await else { return };
    if !acc.perms.contains(Perms::SEND_MESSAGES) {
        return;
    }
    let payload = event("TYPING_START", &json!({ "channel_id": channel_id, "user_id": auth_user.user.id }));
    state
        .gw_v1
        .dispatch_channel(&state.db, acc.server_id, channel_id, &payload)
        .await;
    // TODO later: rate limit typing (one event per few seconds per user/channel)
}

// ---------------------------------------------------------------------------------------------
// The "ready" snapshot
// ---------------------------------------------------------------------------------------------

async fn build_ready(db: &DatabaseConnection, user_id: Uuid) -> Result<(String, Vec<Uuid>), DbErr> {
    let user = users::Entity::find_by_id(user_id)
        .one(db)
        .await?
        .ok_or(DbErr::RecordNotFound("user".into()))?;

    let memberships = server_members::Entity::find()
        .filter(server_members::Column::UserId.eq(user_id))
        .find_also_related(servers::Entity)
        .all(db)
        .await?;
    let servers: Vec<servers::Model> = memberships.into_iter().filter_map(|(_, s)| s).collect();

    let read = read_states::Entity::find()
        .filter(read_states::Column::UserId.eq(user_id))
        .all(db)
        .await?;

    let server_ids: Vec<Uuid> = servers.iter().map(|s| s.id).collect();

    // Entities don't derive Serialize, so build the JSON by hand (or make DTOs, like UserGetDto).
    let servers_json: Vec<_> = servers
        .iter()
        .map(|s| {
            json!({
                "id": s.id,
                "owner_id": s.owner_id,
                "name": s.name,
                "icon_key": s.icon_key,
                "created_at": s.created_at.to_rfc3339(),
            })
        })
        .collect();
    let read_json: Vec<_> = read
        .iter()
        .map(|r| {
            json!({
                "channel_id": r.channel_id,
                "last_read_message_id": r.last_read_message_id,
                "mention_count": r.mention_count,
            })
        })
        .collect();

    let payload = json!({
        "op": "ready",
        "d": { "user": UserGetDto::from(user), "servers": servers_json, "read_states": read_json }
    });
    Ok((payload.to_string(), server_ids))
}