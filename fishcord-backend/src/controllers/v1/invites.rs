use axum::{
    Router, 
    Json,
    extract::{State, Path,},
    routing::{get, post, delete as del},
};
use sea_orm::{ 
    ActiveValue::Set, sea_query::{Expr, ExprTrait, Func}, Condition, ColumnTrait, ActiveModelTrait, PaginatorTrait, TransactionTrait, EntityTrait, QueryFilter,
};
use uuid::Uuid;

use rand::{distr::Alphanumeric, RngExt};

use super::gateway::event;
use super::dtos::{
    InviteCreateDto,
    InviteGetDto,
    InvitePreviewDto,
    ServerInfoDto,
    MemberGetDto,
};
use crate::{
    auth::AuthUser, entities::{bans, server_members, invites, servers}, state::AppState, utils::{
        Response, access::{load_ctxs, require_member, require_server}, kronii, perms::{Perms}}
};

const MAX_AGE_SECS: i64 = 31_536_000; // one year in seconds
const MAX_AGE_DEFAULT_SECS: i64 = 604_800; // one week in seconds

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/servers/:id/invites", post(create))
        .route("/servers/:id/invites", get(list))
        .route("/invites/:code", del(revoke))
        .route("/invites/:code", get(preview))
        .route("/invites/:code", post(redeem))
}

fn new_code() -> String {
    rand::rng().sample_iter(&Alphanumeric).take(8).map(char::from).collect()
}

// POST /api/v1/servers/:id/invites
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(dto): Json<InviteCreateDto>
) -> Result<Response<InviteGetDto>, Response> {
    let ctx = require_member(&state.db, id, auth.user.id).await?;
    require_server(&ctx, Perms::CREATE_INVITE)?;
    if matches!(dto.max_uses, Some(n) if n < 1) {
        return Err(Response::bad_form_field("max_uses", "max uses >= 1"));
    }
    let secs = dto.max_age_seconds.unwrap_or(MAX_AGE_DEFAULT_SECS);
    if secs < 0 || secs > MAX_AGE_SECS {
        return Err(Response::bad_form_field("max_age", "max age must be between 0 and one year"));
    }
    let expires_at = kronii::get_expiration(0, 0, secs);
    let code = new_code();
    let invite = invites::ActiveModel {
        server_id: Set(id),
        code: Set(code),
        inviter_id: Set(Some(auth.user.id)),
        max_uses: Set(dto.max_uses),
        expires_at: Set(Some(expires_at.into())),
        ..Default::default()
    }.insert(&state.db).await?;
    Ok(Response::ok(invite.into()))
}

// GET /api/v1/servers/:id/invites
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>
) -> Result<Response<Vec<InviteGetDto>>, Response> {
    let ctx = require_member(&state.db, id, auth.user.id).await?;
    require_server(&ctx, Perms::MANAGE_SERVER)?;
    let invites = invites::Entity::find()
        .filter(invites::Column::ServerId.eq(id))
        .all(&state.db)
        .await?;
    Ok(Response::ok(invites.into_iter().map(|i| i.into()).collect()))
}

// DELETE /api/v1/servers/:id/invites/:code
pub async fn revoke(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((id, code)): Path<(Uuid, String)>
) -> Result<Response, Response> {
    let ctx = require_member(&state.db, id, auth.user.id).await?;
    require_server(&ctx, Perms::MANAGE_SERVER)?;
    let res = invites::Entity::delete_by_id(code).exec(&state.db).await?;
    if res.rows_affected == 0 {
        return Err(Response::notfound());
    }
    Ok(Response::ok(()))
}

// GET /api/v1/invites/:code
pub async fn preview(
    State(state): State<AppState>,
    Path(code): Path<String>
) -> Result<Response<InvitePreviewDto>, Response> {
    let (invite, server) = invites::Entity::find_by_id(code)
        .find_also_related(servers::Entity)
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    let server = server.ok_or(Response::notfound())?;
    let member_count = server_members::Entity::find()
        .filter(server_members::Column::ServerId.eq(server.id))
        .count(&state.db)
        .await?;
    Ok(Response::ok(
        InvitePreviewDto {
            code: invite.code,
            server_id: server.id,
            server_name: server.name,
            icon_key: server.icon_key,
            member_count: member_count as i64,
        }
    ))
}

// POST /api/v1/invites/:code
pub async fn redeem(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(code): Path<String>
) -> Result<Response<ServerInfoDto>, Response> {
    let (invite, server) = invites::Entity::find_by_id(code.clone())
        .find_also_related(servers::Entity)
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    let server = server.ok_or(Response::notfound())?;
    if bans::Entity::find_by_id((invite.server_id, auth.user.id)).count(&state.db).await? != 0 {
        return Err(Response::forbidden());
    }
    if load_ctxs(&state.db, server.id, &[auth.user.id]).await?.contains_key(&auth.user.id) {
        return Ok(Response::ok(ServerInfoDto::from((server, vec![])))); // fuck your read states
    }
    let txn = state.db.begin().await?;
    let consumed: Option<Uuid> = invites::Entity::update_many()
        .col_expr(
            invites::Column::Uses,
            Expr::col(invites::Column::Uses).add(1),
        )
        .filter(invites::Column::Code.eq(code))
        .filter(
            Condition::any()
                .add(invites::Column::MaxUses.is_null())
                .add(Expr::col(invites::Column::Uses).lt(Expr::col(invites::Column::MaxUses))),
        )
        .filter(
            Condition::any()
                .add(invites::Column::ExpiresAt.is_null())
                .add(Expr::col(invites::Column::ExpiresAt).gt(Func::cust("now"))),
        )
        .exec_with_returning(&txn)
        .await?
        .into_iter()
        .next()
        .map(|invite| invite.server_id);
    consumed.ok_or(Response::notfound())?;
    let member_inserted = server_members::ActiveModel {
        server_id: Set(server.id),
        user_id: Set(auth.user.id),
        ..Default::default()
    }.insert(&txn).await?;
    txn.commit().await?;
    let member = MemberGetDto {
        id: auth.user.id,
        username: auth.user.username,
        display_name: auth.user.display_name,
        nickname: member_inserted.nickname,
        avatar_key: auth.user.avatar_key,
        is_bot: auth.user.is_bot,
        joined_at: member_inserted.joined_at.into(),
        role_ids: vec![server.id],
    };
    state.gw_v1.subscribe_user(auth.user.id, server.id);
    state.gw_v1.dispatch_server(server.id, &event("MEMBER_ADD", &member));
    Ok(Response::ok(ServerInfoDto::from((server, vec![]))))
}