//! Friends and blocking. Each pair has one row per direction (see the migration), so
//! "my friends" is just `WHERE user_id = me`.
use std::collections::HashMap;

use axum::{
    extract::{Path, State},
    routing::{get, put},
    Json, Router,
};
use sea_orm::{
    sea_query::{Expr, ExprTrait, Func},
    ActiveModelTrait,
    ActiveValue::Set,
    ColumnTrait, Condition, DatabaseConnection, DbErr, EntityTrait, QueryFilter, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use super::dtos::UserGetDto;
use super::gateway::event;
use crate::{
    auth::AuthUser,
    entities::{relationships, users},
    state::AppState,
    utils::Response,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(send_request))
        .route("/:user_id", put(accept).delete(remove))
        .route("/:user_id/block", put(block))
}

#[derive(Serialize)]
pub struct RelationshipGetDto {
    pub user: UserGetDto,
    /// "friend" | "pending_out" | "pending_in" | "blocked"
    pub kind: String,
}

#[derive(Deserialize)]
pub struct FriendRequestDto {
    pub username: String,
}

fn rel_dto(user: users::Model, kind: &str) -> RelationshipGetDto {
    RelationshipGetDto { user: user.into(), kind: kind.to_string() }
}

/// True if either user has blocked the other. DMs (next batch) should check this.
pub async fn is_blocked_between(db: &DatabaseConnection, a: Uuid, b: Uuid) -> Result<bool, DbErr> {
    let hit = relationships::Entity::find()
        .filter(relationships::Column::Kind.eq("blocked"))
        .filter(
            Condition::any()
                .add(
                    Condition::all()
                        .add(relationships::Column::UserId.eq(a))
                        .add(relationships::Column::OtherId.eq(b)),
                )
                .add(
                    Condition::all()
                        .add(relationships::Column::UserId.eq(b))
                        .add(relationships::Column::OtherId.eq(a)),
                ),
        )
        .one(db)
        .await?;
    Ok(hit.is_some())
}

async fn find_by_username(db: &DatabaseConnection, name: &str) -> Result<Option<users::Model>, DbErr> {
    users::Entity::find()
        .filter(Expr::expr(Func::lower(Expr::col(users::Column::Username))).eq(name.to_lowercase()))
        .one(db)
        .await
}

// GET /api/v1/relationships
pub async fn list(State(state): State<AppState>, auth: AuthUser) -> Result<Response<Vec<RelationshipGetDto>>, Response> {
    let rows = relationships::Entity::find()
        .filter(relationships::Column::UserId.eq(auth.user.id))
        .all(&state.db)
        .await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.other_id).collect();
    let people: HashMap<Uuid, users::Model> = users::Entity::find()
        .filter(users::Column::Id.is_in(ids))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|u| (u.id, u))
        .collect();
    let items = rows
        .into_iter()
        .filter_map(|r| {
            let u = people.get(&r.other_id)?.clone();
            Some(rel_dto(u, &r.kind))
        })
        .collect();
    Ok(Response::ok(items))
}

/// Both rows become "friend" and both people hear about it.
async fn make_friends(state: &AppState, a: Uuid, b: Uuid) -> Result<(), Response> {
    let txn = state.db.begin().await?;
    relationships::Entity::update_many()
        .col_expr(relationships::Column::Kind, Expr::value("friend"))
        .filter(
            Condition::any()
                .add(
                    Condition::all()
                        .add(relationships::Column::UserId.eq(a))
                        .add(relationships::Column::OtherId.eq(b)),
                )
                .add(
                    Condition::all()
                        .add(relationships::Column::UserId.eq(b))
                        .add(relationships::Column::OtherId.eq(a)),
                ),
        )
        .exec(&txn)
        .await?;
    txn.commit().await?;

    let people = users::Entity::find()
        .filter(users::Column::Id.is_in([a, b]))
        .all(&state.db)
        .await?;
    for (me, them) in [(a, b), (b, a)] {
        if let Some(u) = people.iter().find(|u| u.id == them) {
            let payload = event("RELATIONSHIP_UPDATE", &rel_dto(u.clone(), "friend"));
            state.gw_v1.send_to_user(me, &payload);
        }
    }
    Ok(())
}

// POST /api/v1/relationships   {"username": "..."}
pub async fn send_request(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(body): Json<FriendRequestDto>,
) -> Result<Response<RelationshipGetDto>, Response> {
    let me = auth.user.id;
    if auth.is_bot {
        return Err(Response::forbidden());
    }
    let target = find_by_username(&state.db, body.username.trim())
        .await?
        .ok_or(Response::notfound())?;
    if target.is_bot || target.id == me {
        return Err(Response::bad_request("you can't add that user"));
    }

    // they blocked me: same answer whatever the reason, so blocks can't be probed
    if let Some(theirs) = relationships::Entity::find_by_id((target.id, me)).one(&state.db).await? {
        if theirs.kind == "blocked" {
            return Err(Response::bad_request("couldn't send a request to that user"));
        }
    }

    if let Some(mine) = relationships::Entity::find_by_id((me, target.id)).one(&state.db).await? {
        return match mine.kind.as_str() {
            "friend" => Err(Response::bad_request("you're already friends")),
            "pending_out" => Ok(Response::ok(rel_dto(target, "pending_out"))),
            "pending_in" => {
                // they already asked me: sending a request back just accepts theirs
                make_friends(&state, me, target.id).await?;
                Ok(Response::ok(rel_dto(target, "friend")))
            }
            _ => Err(Response::bad_request("you blocked this user; unblock them first")),
        };
    }

    let txn = state.db.begin().await?;
    for (user_id, other_id, kind) in [(me, target.id, "pending_out"), (target.id, me, "pending_in")] {
        relationships::ActiveModel {
            user_id: Set(user_id),
            other_id: Set(other_id),
            kind: Set(kind.to_string()),
            ..Default::default()
        }
        .insert(&txn)
        .await?;
    }
    txn.commit().await?;

    state.gw_v1.send_to_user(me, &event("RELATIONSHIP_ADD", &rel_dto(target.clone(), "pending_out")));
    state.gw_v1.send_to_user(target.id, &event("RELATIONSHIP_ADD", &rel_dto(auth.user.clone(), "pending_in")));
    Ok(Response::ok(rel_dto(target, "pending_out")))
}

// PUT /api/v1/relationships/:user_id    (accept an incoming request)
pub async fn accept(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(other_id): Path<Uuid>,
) -> Result<Response, Response> {
    let row = relationships::Entity::find_by_id((auth.user.id, other_id))
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    if row.kind != "pending_in" {
        return Err(Response::bad_request("no incoming request from that user"));
    }
    make_friends(&state, auth.user.id, other_id).await?;
    Ok(Response::ok(()))
}

// DELETE /api/v1/relationships/:user_id
// One endpoint for: cancel a request, decline a request, unfriend, unblock.
pub async fn remove(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(other_id): Path<Uuid>,
) -> Result<Response, Response> {
    let me = auth.user.id;
    let mine = relationships::Entity::find_by_id((me, other_id))
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;

    let txn = state.db.begin().await?;
    relationships::Entity::delete_by_id((me, other_id)).exec(&txn).await?;
    // their side goes too, unless it is their block against me (that is theirs to undo)
    let theirs = relationships::Entity::delete_many()
        .filter(relationships::Column::UserId.eq(other_id))
        .filter(relationships::Column::OtherId.eq(me))
        .filter(relationships::Column::Kind.ne("blocked"))
        .exec(&txn)
        .await?;
    txn.commit().await?;

    state
        .gw_v1
        .send_to_user(me, &event("RELATIONSHIP_REMOVE", &json!({ "user_id": other_id })));
    if mine.kind != "blocked" && theirs.rows_affected > 0 {
        state
            .gw_v1
            .send_to_user(other_id, &event("RELATIONSHIP_REMOVE", &json!({ "user_id": me })));
    }
    Ok(Response::ok(()))
}

// PUT /api/v1/relationships/:user_id/block
pub async fn block(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(other_id): Path<Uuid>,
) -> Result<Response<RelationshipGetDto>, Response> {
    let me = auth.user.id;
    if other_id == me {
        return Err(Response::bad_request("you can't block yourself"));
    }
    let target = users::Entity::find_by_id(other_id)
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;

    let txn = state.db.begin().await?;
    match relationships::Entity::find_by_id((me, other_id)).one(&txn).await? {
        Some(row) => {
            let mut active: relationships::ActiveModel = row.into();
            active.kind = Set("blocked".to_string());
            active.update(&txn).await?;
        }
        None => {
            relationships::ActiveModel {
                user_id: Set(me),
                other_id: Set(other_id),
                kind: Set("blocked".to_string()),
                ..Default::default()
            }
            .insert(&txn)
            .await?;
        }
    }
    let theirs = relationships::Entity::delete_many()
        .filter(relationships::Column::UserId.eq(other_id))
        .filter(relationships::Column::OtherId.eq(me))
        .filter(relationships::Column::Kind.ne("blocked"))
        .exec(&txn)
        .await?;
    txn.commit().await?;

    state
        .gw_v1
        .send_to_user(me, &event("RELATIONSHIP_UPDATE", &rel_dto(target.clone(), "blocked")));
    if theirs.rows_affected > 0 {
        // they only learn that the friendship/request is gone, never that it was a block
        state
            .gw_v1
            .send_to_user(other_id, &event("RELATIONSHIP_REMOVE", &json!({ "user_id": me })));
    }
    Ok(Response::ok(rel_dto(target, "blocked")))
}
