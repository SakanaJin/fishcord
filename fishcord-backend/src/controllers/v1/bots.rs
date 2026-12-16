use axum::{
    Router, 
    Json,
    extract::{State,},
    routing::{post,},
};
use sea_orm::{ 
    ActiveValue::Set, ActiveModelTrait, TransactionTrait,
};
use uuid::Uuid;

use super::dtos::{
    BotCreateDto,
    LoginResponseDto,
};
use super::auth::{
    valid_username,
};
use crate::{
    auth::{AuthUser, hash_token, new_token}, entities::{ users, bots}, state::AppState, utils::{
        Response,}
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", post(create))
}

// creates bot account shows token once use it as `Authorization: Bot <token>`
// (REST) or in the gateway identify frame. Bots join servers by redeeming an invite.

// POST /api/v1/bots
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(dto): Json<BotCreateDto>
) -> Result<Response<LoginResponseDto>, Response> {
    if auth.user.is_bot {
        return Err(Response::forbidden());
    }
    let username = dto.username.trim().to_string();
    if !valid_username(&username) {
        return Err(Response::bad_form_field("username", "username must be 2-32 chars: letters, digits, _ . -"));
    }
    let id = Uuid::now_v7();
    let token = new_token();
    let user_active = users::ActiveModel {
        id: Set(id),
        username: Set(username),
        ..Default::default()
    };
    let bot_active = bots::ActiveModel {
        user_id: Set(id),
        owner_id: Set(auth.user.id),
        token_hash: Set(hash_token(&token)),
        ..Default::default()
    };
    let txn = state.db.begin().await?;
    let user_inserted = user_active.insert(&txn).await?;
    bot_active.insert(&txn).await?;
    txn.commit().await?;
    Ok(Response::ok(LoginResponseDto {token, user: user_inserted.into()}))
}