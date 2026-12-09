use argon2::{
    password_hash::{rand_core::{OsRng, RngCore}, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    async_trait, extract::{
        FromRef,
        FromRequestParts,
    }, 
    http::{header::AUTHORIZATION, request::Parts,}
};
use sea_orm::{EntityTrait, QueryFilter, ColumnTrait, DatabaseConnection};
use chrono::Utc;
use sha2::{Sha256, Digest};
use uuid::Uuid;

use crate::{
    entities::{
        bots, sessions, users,
    }, state::AppState, utils::Response,
};

#[derive(Debug, Clone, Copy)]
pub struct AuthUser {
    pub id: Uuid,
    pub is_bot: bool,
    pub session_id: Option<Uuid>,
}

// 32 random bytes from the OS, as 64 hex chars. No extra crates needed.
pub fn new_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// Only the SHA-256 of a token is ever stored. Tokens are 256 random bits, so a fast hash is fine.
pub fn hash_token(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

pub fn hash_password(plain: &str) -> Result<String, argon2::password_hash::Error> {
    let salt = SaltString::generate(&mut OsRng);
    Ok(Argon2::default()
        .hash_password(plain.as_bytes(), &salt)?
        .to_string())
}

pub fn verify_password(plain: &str, hashed: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hashed) else {
        return false;
    };
    Argon2::default()
        .verify_password(plain.as_bytes(), &parsed)
        .is_ok()
}

// Accepts `Bearer <session token>`, `Bot <bot token>`, or a bare session token.
pub async fn authenticate(db: &DatabaseConnection, raw: &str) -> Result<AuthUser, Response> {
    let raw = raw.trim();
    if let Some(token) = raw.strip_prefix("Bot ") {
        let bot = bots::Entity::find()
            .filter(bots::Column::TokenHash.eq(hash_token(token.trim())))
            .one(db)
            .await?
            .ok_or(Response::unauthorized())?;
        return Ok(AuthUser {id: bot.user_id, is_bot: true, session_id: None});
    }
    let token = raw.strip_prefix("Bearer ").unwrap_or(raw).trim();
    let session = sessions::Entity::find()
        .filter(sessions::Column::TokenHash.eq(hash_token(token)))
        .filter(sessions::Column::ExpiresAt.gt(Utc::now()))
        .one(db)
        .await?
        .ok_or(Response::unauthorized())?;
    Ok(AuthUser {id: session.user_id, is_bot: false, session_id: Some(session.id)})
}


pub struct CurrentUser {
    pub user: users::Model,
    pub session_id: Uuid,
}
#[async_trait]
impl<S> FromRequestParts<S> for CurrentUser
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);

        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or(Response::unauthorized_reason("Not Authenticated"))?;

        let hash = Sha256::digest(token.as_bytes()).to_vec();

        let (session, user) = sessions::Entity::find()
            .filter(sessions::Column::TokenHash.eq(hash))
            .filter(sessions::Column::ExpiresAt.gt(Utc::now().fixed_offset()))
            .find_also_related(users::Entity)
            .one(&app_state.db)
            .await?
            .ok_or(Response::unauthorized_reason("Invalid Session"))?;

        let user = user.ok_or(Response::unauthorized_reason("User Not Found"))?;
        Ok(CurrentUser{user, session_id: session.id})
    }
}