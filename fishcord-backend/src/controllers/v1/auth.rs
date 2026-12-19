use axum::{
    Json,
    Router, 
    extract::{State},
    routing::{get, post},
    http::{header::USER_AGENT, HeaderMap},
};
use sea_orm::{ 
    Set, ColumnTrait, EntityTrait, QueryFilter, ActiveModelTrait, TransactionTrait, ModelTrait,
};
use uuid::Uuid;
use sha2::{Digest, Sha256};

use super::dtos::{LoginDto, LoginResponseDto, UserGetDto, UserCreateDto,};
use crate::{
    auth::{AuthUser, new_token, verify_password, hash_password}, entities::{ sessions, user_create_tokens, user_credentials, users,
    }, state::AppState, utils::Response,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/login", post(login))
        .route("/me", get(me))
        .route("/logout", post(logout))
        .route("/", post(register))
}

pub fn valid_username(u: &str) -> bool {
    let n = u.chars().count();
    (2..=32).contains(&n) && u.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '-'))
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
        .await?
        .ok_or(Response::bad_form_field("password", "Invalid email or password"))?;

    let password = login_dto.password;
    let stored_hash = creds.password_hash.clone();
    if password.is_empty() {
        return Err(Response::bad_form_field("password", "Field cannot be empty"));
    }
    let valid = tokio::task::spawn_blocking(move || verify_password(&password, &stored_hash))
        .await?;
    if !valid {
        return Err(Response::bad_form_field("password", "Invalid email or password"));
    }

    let user = users::Entity::find_by_id(creds.user_id)
        .one(&state.db)
        .await?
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
    current: AuthUser
) -> Response<UserGetDto> {
    Response::ok(current.user.into())
}

// POST /api/v1/auth/logout
pub async fn logout(
    State(state): State<AppState>,
    current: AuthUser
) -> Result<Response<()>, Response> {
    let session_id = current.session_id.ok_or(Response::forbidden())?;
    sessions::Entity::delete_by_id(session_id)
        .exec(&state.db)
        .await?;
    state.gw_v1.disconnect_session(session_id);
    Ok(Response::ok(()))
}

// user_create_tokens created via cli
// POST /api/v1/auth
pub async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(dto): Json<UserCreateDto>
) -> Result<Response<LoginResponseDto>, Response> {
    let username = dto.username.trim().to_string();
    let email = dto.email.trim().to_string();
    let row = user_create_tokens::Entity::find()
        .filter(user_create_tokens::Column::Email.eq(email.clone()))
        .one(&state.db)
        .await?
        .ok_or(Response::forbidden())?;
    if row.token_hash != Sha256::digest(dto.token.as_bytes()).to_vec() {
        return Err(Response::forbidden());
    }
    if !valid_username(&dto.username) {
        return Err(Response::bad_form_field("username", "your username sucks try again"));
    }
    if !(8..=128).contains(&dto.password.chars().count()) {
        return Err(Response::bad_form_field("password", "password must be 8-128 characters"));
    }

    let txn = state.db.begin().await?;
    let id = Uuid::now_v7();
    let user = users::ActiveModel {
        id: Set(id),
        username: Set(username),
        display_name: Set(dto.display_name),
        is_bot: Set(false),
        ..Default::default()
    }.insert(&txn).await?;
    user_credentials::ActiveModel {
        email: Set(email),
        user_id: Set(id),
        password_hash: Set(hash_password(&dto.password).map_err(|_| Response::internalerr())?),
        ..Default::default()
    }.insert(&txn).await?;
    let token = new_token();
    let user_agent = headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    sessions::ActiveModel {
        user_id: Set(id),
        token_hash: Set(Sha256::digest(token.as_bytes()).to_vec()),
        user_agent: Set(user_agent),
        ..Default::default()
    }
    .insert(&txn)
    .await
    .map_err(|_| Response::internalerr())?;
    row.delete(&txn).await?;
    txn.commit().await?;
    Ok(
        Response::ok(
            LoginResponseDto {
                token: token,
                user: user.into(),
            }
        )
    )
}