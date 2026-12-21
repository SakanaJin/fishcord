//! 1:1 direct messages. A DM is a row in `channels` (kind = 'dm', no server) plus a row in
//! `dm_channels` naming the two people, so messages, attachments, reactions and read states all
//! work through the same endpoints as server channels. Only *opening* one is new.
use std::collections::HashMap;

use axum::{extract::State, routing::get, Json, Router};
use sea_orm::{
    sea_query::{Expr, ExprTrait, OnConflict},
    ActiveModelTrait,
    ActiveValue::Set,
    ColumnTrait, Condition, DatabaseConnection, DbErr, EntityTrait, QueryFilter, QueryOrder, SqlErr,
    TransactionTrait,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::dtos::{
    DmChannelDto,
    OpenDmDto,
};
use super::gateway::event;
use super::relationships::is_blocked_between;
use crate::{
    auth::AuthUser,
    entities::{channels, dm_channels, messages, read_states, relationships, server_members, users},
    state::AppState,
    utils::Response,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(list).post(open))
}

fn peer_of(row: &dm_channels::Model, me: Uuid) -> Uuid {
    if row.user_a == me {
        row.user_b
    } else {
        row.user_a
    }
}

/// All of a user's DMs, most recently active first. (Also used by the gateway's `ready`.)
pub async fn list_for_user(db: &DatabaseConnection, user_id: Uuid) -> Result<Vec<DmChannelDto>, DbErr> {
    let rows = dm_channels::Entity::find()
        .filter(
            Condition::any()
                .add(dm_channels::Column::UserA.eq(user_id))
                .add(dm_channels::Column::UserB.eq(user_id)),
        )
        .all(db)
        .await?;
    let peer_ids: Vec<Uuid> = rows.iter().map(|r| peer_of(r, user_id)).collect();
    let people: HashMap<Uuid, users::Model> = users::Entity::find()
        .filter(users::Column::Id.is_in(peer_ids))
        .all(db)
        .await?
        .into_iter()
        .map(|u| (u.id, u))
        .collect();

    let mut out = Vec::new();
    for row in rows {
        let Some(peer) = people.get(&peer_of(&row, user_id)) else { continue };
        // one small query per DM; with a handful of DMs that is nothing
        let last = messages::Entity::find()
            .filter(messages::Column::ChannelId.eq(row.channel_id))
            .order_by_desc(messages::Column::Id)
            .one(db)
            .await?
            .map(|m| m.id);
        out.push(DmChannelDto { id: row.channel_id, user: peer.clone().into(), last_message_id: last });
    }
    out.sort_by(|a, b| b.last_message_id.cmp(&a.last_message_id));
    Ok(out)
}

async fn find_pair(db: &DatabaseConnection, a: Uuid, b: Uuid) -> Result<Option<dm_channels::Model>, DbErr> {
    dm_channels::Entity::find()
        .filter(dm_channels::Column::UserA.eq(a))
        .filter(dm_channels::Column::UserB.eq(b))
        .one(db)
        .await
}

async fn are_friends(db: &DatabaseConnection, a: Uuid, b: Uuid) -> Result<bool, DbErr> {
    Ok(relationships::Entity::find_by_id((a, b))
        .one(db)
        .await?
        .map_or(false, |r| r.kind == "friend"))
}

async fn share_server(db: &DatabaseConnection, a: Uuid, b: Uuid) -> Result<bool, DbErr> {
    let mine: Vec<Uuid> = server_members::Entity::find()
        .filter(server_members::Column::UserId.eq(a))
        .all(db)
        .await?
        .into_iter()
        .map(|m| m.server_id)
        .collect();
    if mine.is_empty() {
        return Ok(false);
    }
    let hit = server_members::Entity::find()
        .filter(server_members::Column::UserId.eq(b))
        .filter(server_members::Column::ServerId.is_in(mine))
        .one(db)
        .await?;
    Ok(hit.is_some())
}

// GET /api/v1/dms
pub async fn list(State(state): State<AppState>, auth: AuthUser) -> Result<Response<Vec<DmChannelDto>>, Response> {
    Ok(Response::ok(list_for_user(&state.db, auth.user.id).await?))
}

// POST /api/v1/dms   {"user_id": "..."}   -> opens the DM, or returns the existing one
pub async fn open(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(body): Json<OpenDmDto>,
) -> Result<Response<DmChannelDto>, Response> {
    let me = auth.user.id;
    let other = body.user_id;
    if other == me {
        return Err(Response::bad_request("you can't DM yourself"));
    }
    let target = users::Entity::find_by_id(other)
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    // same answer whether it's a block or a stranger, so neither can be probed
    if is_blocked_between(&state.db, me, other).await?
        || !(are_friends(&state.db, me, other).await? || share_server(&state.db, me, other).await?)
    {
        return Err(Response::bad_request("you can't message that user"));
    }

    // the pair is stored ordered, so (me, other) and (other, me) are the same DM
    let (a, b) = if me < other { (me, other) } else { (other, me) };
    if let Some(existing) = find_pair(&state.db, a, b).await? {
        return Ok(Response::ok(dto_for(existing.channel_id, target, &state.db).await?));
    }

    let id = Uuid::now_v7();
    let txn = state.db.begin().await?;
    channels::ActiveModel {
        id: Set(id),
        server_id: Set(None),
        parent_id: Set(None),
        last_message_id: Set(None),
        kind: Set("dm".to_string()),
        name: Set("dm".to_string()),
        topic: Set(None),
        position: Set(0),
        ..Default::default()
    }
    .insert(&txn)
    .await?;
    let pair = dm_channels::ActiveModel { channel_id: Set(id), user_a: Set(a), user_b: Set(b) }
        .insert(&txn)
        .await;
    match pair {
        Ok(_) => txn.commit().await?,
        Err(e) if matches!(e.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) => {
            // both people opened it at the same moment; the other request won
            drop(txn);
            let existing = find_pair(&state.db, a, b).await?.ok_or(Response::internalerr())?;
            return Ok(Response::ok(dto_for(existing.channel_id, target, &state.db).await?));
        }
        Err(e) => return Err(e.into()),
    }

    // each side sees the *other* person
    let mine = DmChannelDto { id, user: target.clone().into(), last_message_id: None };
    let theirs = DmChannelDto { id, user: auth.user.clone().into(), last_message_id: None };
    state.gw_v1.send_to_user(me, &event("DM_CHANNEL_CREATE", &mine));
    state.gw_v1.send_to_user(other, &event("DM_CHANNEL_CREATE", &theirs));
    Ok(Response::ok(mine))
}

async fn dto_for(channel_id: Uuid, peer: users::Model, db: &DatabaseConnection) -> Result<DmChannelDto, DbErr> {
    let last = messages::Entity::find()
        .filter(messages::Column::ChannelId.eq(channel_id))
        .order_by_desc(messages::Column::Id)
        .one(db)
        .await?
        .map(|m| m.id);
    Ok(DmChannelDto { id: channel_id, user: peer.into(), last_message_id: last })
}

/// Read-state bookkeeping for a new DM message: the author is caught up, and the other person
/// gets +1 (every DM message counts like a mention, as in Discord).
pub async fn bump_dm_read_state(
    db: &DatabaseConnection,
    channel_id: Uuid,
    message_id: Uuid,
    author_id: Uuid,
    participants: &[Uuid],
) -> Result<(), DbErr> {
    let mine = read_states::ActiveModel {
        user_id: Set(author_id),
        channel_id: Set(channel_id),
        server_id: Set(None),
        last_read_message_id: Set(Some(message_id)),
        mention_count: Set(0),
    };
    read_states::Entity::insert(mine)
        .on_conflict(
            OnConflict::columns([read_states::Column::UserId, read_states::Column::ChannelId])
                .update_columns([read_states::Column::LastReadMessageId, read_states::Column::MentionCount])
                .to_owned(),
        )
        .exec(db)
        .await?;

    for peer in participants.iter().filter(|u| **u != author_id) {
        let theirs = read_states::ActiveModel {
            user_id: Set(*peer),
            channel_id: Set(channel_id),
            server_id: Set(None),
            mention_count: Set(1),
            ..Default::default()
        };
        read_states::Entity::insert(theirs)
            .on_conflict(
                OnConflict::columns([read_states::Column::UserId, read_states::Column::ChannelId])
                    .value(
                        read_states::Column::MentionCount,
                        Expr::col((read_states::Entity, read_states::Column::MentionCount)).add(1),
                    )
                    .to_owned(),
            )
            .exec(db)
            .await?;
    }
    Ok(())
}
