use axum::{
    Router, 
    Json,
    extract::{State, Path, Query, Multipart},
    routing::{get, post, delete, put},
};
use sea_orm::{ 
    EntityTrait, 
    Set,
    ActiveModelTrait
};
use uuid::Uuid;

use super::dtos::{UserGetDto, UserUpdateDto};
use crate::{
    state::AppState,
    utils::{
        Response,
    },
    entities::users,
    auth::AuthUser,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/:id", get(get_by_id))
        .route("/", put(update_me))
}

// GET /api/v1/users/:id
pub async fn get_by_id(
    State(state): State<AppState>,
    Path(id): Path<Uuid>
) -> Result<Response<UserGetDto>, Response> {
    let user = users::Entity::find_by_id(id)
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;

    Ok(Response::ok(user.into()))
}

// PUT /api/v1/users
pub async fn update_me(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(dto): Json<UserUpdateDto>
) -> Result<Response<UserGetDto>, Response> {
    let mut user_active: users::ActiveModel = auth.user.into();
    if let Some(dname) = dto.display_name {
        if dname.trim().is_empty() || dname.chars().count() > 32 {
            return Err(Response::bad_form_field("name", "display name must be 1-32 characters"));
        }
        user_active.display_name = Set(Some(dname));
    }
    if let Some(bio) = dto.bio {
        if bio.chars().count() > 777 {
            return Err(Response::bad_form_field("bio", "bruh get a simpler life"));
        }
        user_active.bio = Set(Some(bio));
    }
    let user_updated = user_active.update(&state.db).await?;
    Ok(Response::ok(user_updated.into()))
}