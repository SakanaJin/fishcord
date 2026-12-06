use axum::{
    Router, 
    extract::{State, Path, Query, Multipart},
    routing::{get, post, delete, put},
};
use sea_orm::{ 
    EntityTrait, 
};
use uuid::Uuid;

use super::dtos::UserGetDto;
use crate::{
    state::AppState,
    utils::Response,
    entities::users,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/:id", get(get_by_id))
}

// GET /api/v1/users/:id
pub async fn get_by_id(
    State(state): State<AppState>,
    Path(id): Path<Uuid>
) -> Result<Response<UserGetDto>, Response> {
    let user = users::Entity::find_by_id(id)
        .one(&state.db)
        .await
        .map_err(|_| Response::internalerr())?
        .ok_or(Response::notfound("User not found"))?;

    Ok(Response::ok(user.into()))
}