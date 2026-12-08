use axum::{
    Json,
    Router, 
    extract::{State, Path, Query, Multipart},
    routing::{get, post, delete, put},
    http::{header::USER_AGENT, HeaderMap, StatusCode},
};
use argon2::password_hash::rand_core::{OsRng, RngCore};
use sea_orm::{ 
    Set, ColumnTrait, EntityTrait, QueryFilter, ActiveModelTrait,
};
use uuid::Uuid;
use sha2::{Digest, Sha256};

use super::dtos::{LoginDto, LoginResponseDto, UserGetDto};
use crate::{
    auth::{CurrentUser, verify_password}, entities::{ sessions, user_credentials, users,
    }, state::AppState, utils::Response,
};

// 32 random bytes from the OS, as 64 hex chars. No extra crates needed.
fn new_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/login", post(login))
        .route("/me", get(me))
        .route("/logout", post(logout))
}

// POST /api/v1/auth/login
pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(login_dto): Json<LoginDto>,
) -> Result<Response<LoginResponseDto>, Response> {
    let email = login_dto.email.trim().to_lowercase();
    if email.is_empty() {
        return Err(Response::bad_form_field("email", "Field cannot be empty"));
    }

    let creds = user_credentials::Entity::find()
        .filter(user_credentials::Column::Email.eq(email))
        .one(&state.db)
        .await
        .map_err(|_| Response::internalerr())?
        .ok_or(Response::bad_form_field("password", "Invalid email or password"))?;

    let password = login_dto.password;
    let stored_hash = creds.password_hash.clone();
    if password.is_empty() {
        return Err(Response::bad_form_field("password", "Field cannot be empty"));
    }
    let valid = tokio::task::spawn_blocking(move || verify_password(&password, &stored_hash))
        .await
        .map_err(|_| Response::internalerr())?;
    if !valid {
        return Err(Response::bad_form_field("password", "Invalid email or password"));
    }

    let user = users::Entity::find_by_id(creds.user_id)
        .one(&state.db)
        .await
        .map_err(|_| Response::internalerr())?
        .ok_or(Response::bad_form_field("password", "Invalid email or password"))?;

    let token = new_token();
    let user_agent = headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    sessions::ActiveModel {
        user_id: Set(user.id),
        token_hash: Set(Sha256::digest(token.as_bytes()).to_vec()),
        user_agent: Set(user_agent),
        ..Default::default()
    }
    .insert(&state.db)
    .await
    .map_err(|_| Response::internalerr())?;

    Ok(Response::ok(LoginResponseDto{token, user: user.into()}))
}

// GET /api/v1/auth/me
pub async fn me(
    current: CurrentUser
) -> Response<UserGetDto> {
    Response::ok(current.user.into())
}

// POST /api/v1/auth/logout
pub async fn logout(
    State(state): State<AppState>,
    current: CurrentUser
) -> Result<Response<()>, Response> {
    sessions::Entity::delete_by_id(current.session_id)
        .exec(&state.db)
        .await
        .map_err(|_| Response::internalerr())?;
    Ok(Response::ok(()))
}