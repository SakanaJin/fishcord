use axum::{
    Router, 
    Json,
    extract::{State, Path,},
    routing::{post, delete as del, put},
};
use sea_orm::{ 
    ActiveValue::Set, ColumnTrait, ModelTrait, ActiveModelTrait, EntityTrait, QueryFilter,
};
use uuid::Uuid;

use super::dtos::{
    RoleGetDto,
    RoleCreateDto,
    RoleUpdateDto,
    MemberGetDto,
};
use super::gateway::event;
use crate::{
    auth::AuthUser, entities::{ member_roles, roles, server_members, users}, state::AppState, utils::{
        Response, access::{Ctx, require_member, require_server}, perms::Perms, }
};

const MAX_NAME_SIZE: usize = 100;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/:id/roles", post(create))
        .route("/:server_id/roles/:role_id", put(update))
        .route("/:server_id/roles/:role_id", del(delete))
        .route("/:server_id/roles/:role_id/users/:user_id", post(assign))
        .route("/:server_id/roles/:role_id/users/:user_id", del(unassign))
}

fn check_name(name: &str) -> Result<String, Response> {
    let s = name.trim();
    if s.is_empty() {
        return Err(Response::bad_form_field("name", "cannot be empty"));
    }
    if s.chars().count() > MAX_NAME_SIZE {
        return Err(Response::bad_form_field("name", format!("too long: >{MAX_NAME_SIZE}")));
    }
    Ok(s.to_string())
}

fn parse_perms(s: &str) -> Result<Perms, Response> {
    let n: u64 = s.parse().map_err(|_| Response::bad_request("Some stuff happend and yea I just don't feel like it"))?;
    Ok(Perms::from_bits_truncate(n))
}

fn require_below(actor: &Ctx, position: i32) -> Result<(), Response> {
    if actor.is_owner || position < actor.top_position {
        Ok(())
    }
    else {
        Err(Response::forbidden())
    }
}

// POST /api/v1/servers/:id/roles
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(dto): Json<RoleCreateDto>
) -> Result<Response<RoleGetDto>, Response> {
    let actor_ctx = require_member(&state.db, id, auth.user.id).await?;
    require_server(&actor_ctx, Perms::MANAGE_ROLES)?;
    let name = check_name(&dto.name)?;
    let perms = dto.permissions.as_deref().map(parse_perms).transpose()?.unwrap_or_else(Perms::empty);
    if !actor_ctx.server_perms().contains(perms) {
        return Err(Response::forbidden());
    }
    let position = dto.position.unwrap_or(1).max(1);
    require_below(&actor_ctx, position)?;

    let role_id = Uuid::now_v7();
    let role_active = roles::ActiveModel {
        id: Set(role_id),
        server_id: Set(id),
        name: Set(name),
        color: Set(dto.color),
        permissions: Set(perms.bits() as i64),
        position: Set(position),
        ..Default::default()
    };
    let role_inserted = role_active.insert(&state.db).await?;
    let role_dto = role_inserted.into();
    state.gw_v1.dispatch_server(id, &event("ROLE_CREATE", &role_dto));
    Ok(Response::ok(role_dto))
}

// PUT /api/v1/servers/:server_id/roles/:role_id
pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((server_id, role_id)): Path<(Uuid, Uuid)>,
    Json(dto): Json<RoleUpdateDto>
) -> Result<Response<RoleGetDto>, Response> {
    let actor_ctx = require_member(&state.db, server_id, auth.user.id).await?;
    require_server(&actor_ctx, Perms::MANAGE_ROLES)?;
    let role = roles::Entity::find_by_id(role_id)
        .filter(roles::Column::ServerId.eq(server_id))
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    let is_everyone = role_id == server_id;
    if is_everyone {
        // @everyone: only perms can change
        if dto.name.is_some() || dto.position.is_some() || dto.color.is_some() {
            return Err(Response::bad_request("@everyone can only change perms"));
        }
        else {
            require_below(&actor_ctx, role.position)?;
        }
    }

    let mut role_active: roles::ActiveModel = role.clone().into();
    let new_perms = dto.permissions.as_deref().map(parse_perms).transpose()?;
    if let Some(np) = new_perms {
        let added = np & !Perms::from_bits_truncate(role.permissions as u64);
        if !actor_ctx.server_perms().contains(added) {
            return Err(Response::forbidden());
        }
        role_active.permissions = Set(np.bits() as i64);
    }
    if let Some(pos) = dto.position {
        if pos < 1 {
            return Err(Response::bad_request("position must be >= 1"));
        }
        require_below(&actor_ctx, pos)?;
        role_active.position = Set(pos);
    }
    match dto.name {
        Some(n) => {
            role_active.name = Set(check_name(&n)?);
        }
        None => {},
    };
    role_active.color = Set(dto.color);
    let role_inserted = role_active.update(&state.db).await?;
    let role_dto = role_inserted.into();
    state.gw_v1.dispatch_server(server_id, &event("ROLE_UPDATE", &role_dto));
    Ok(Response::ok(role_dto))
}

// DELETE /api/v1/servers/:server_id/roles/:role_id
pub async fn delete(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((server_id, role_id)): Path<(Uuid, Uuid)>
) -> Result<Response, Response> {
    let actor_ctx = require_member(&state.db, server_id, auth.user.id).await?;
    require_server(&actor_ctx, Perms::MANAGE_ROLES)?;
    if role_id == server_id {
        return Err(Response::bad_request(">:("));
    }
    let role = roles::Entity::find_by_id(role_id)
        .filter(roles::Column::ServerId.eq(server_id))
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    require_below(&actor_ctx, role.position)?;
    role.delete(&state.db).await?;
    state.gw_v1.dispatch_server(server_id, &event("ROLE_DELETE", &serde_json::json!({"server_id": server_id, "id": role_id})));
    Ok(Response::ok(()))
}

async fn check_assign(
    state: &AppState,
    actor_id: Uuid,
    server_id: Uuid, 
    target_id: Uuid,
    role_id: Uuid
) -> Result<(), Response> {
    let actor_ctx = require_member(&state.db, server_id, actor_id).await?;
    require_server(&actor_ctx, Perms::MANAGE_ROLES)?;
    if role_id == server_id {
        return Err(Response::bad_request("BRO ITS IN THE NAME"));
    }
    let role = roles::Entity::find_by_id(role_id)
        .filter(roles::Column::ServerId.eq(server_id))
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    require_below(&actor_ctx, role.position)?;
    let target = require_member(&state.db, server_id, target_id).await.map_err(|_| Response::notfound())?;
    if target.is_owner && !actor_ctx.is_owner {
        return Err(Response::forbidden());
    }
    Ok(())
}

async fn announce_member(state: &AppState, server_id: Uuid, user_id: Uuid) -> Result<MemberGetDto, Response>{
    let (member, user) = server_members::Entity::find_by_id((server_id, user_id))
        .find_also_related(users::Entity)
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    let roles = member.find_related(member_roles::Entity).all(&state.db).await?;
    let member_dto = MemberGetDto::try_from((member, vec![user.unwrap()], roles)).ok().unwrap();
    state.gw_v1.dispatch_server(server_id, &event("MEMBER_UPDATE", &member_dto));
    Ok(member_dto)
}

// POST /api/v1/servers/:server_id/roles/:role_id/users/:user_id
pub async fn assign(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((server_id, role_id, target_id)): Path<(Uuid, Uuid, Uuid)>
) -> Result<Response<MemberGetDto>, Response> {
    check_assign(&state, auth.user.id, server_id, target_id, role_id).await?;
    let member_role = member_roles::ActiveModel {
        user_id: Set(target_id),
        server_id: Set(server_id),
        role_id: Set(role_id),
    };
    member_role.insert(&state.db).await?;
    let member_dto = announce_member(&state, server_id, target_id).await?;
    Ok(Response::ok(member_dto))
}

// DELETE /api/v1/servers/:server_id/roles/:role_id/users/:user_id
pub async fn unassign(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((server_id, role_id, target_id)): Path<(Uuid, Uuid, Uuid)>
) -> Result<Response<MemberGetDto>, Response> {
    check_assign(&state, auth.user.id, server_id, target_id, role_id).await?;
    let res = member_roles::Entity::delete_by_id((server_id, target_id, role_id))
        .exec(&state.db)
        .await?;
    if res.rows_affected == 0 {
        return Err(Response::notfound());
    }
    let member_dto = announce_member(&state, server_id, target_id).await?;
    Ok(Response::ok(member_dto))
}