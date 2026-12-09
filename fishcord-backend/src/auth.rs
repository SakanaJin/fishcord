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
use sea_orm::{EntityTrait, QueryFilter, ColumnTrait, DatabaseConnection, JoinType, QuerySelect};
use chrono::Utc;
use sha2::{Sha256, Digest};
use uuid::Uuid;

use crate::{
    entities::{
        bots, sessions, users,
    }, state::AppState, utils::Response,
};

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

pub struct AuthUser {
    pub user: users::Model,
    pub session_id: Option<Uuid>,
    pub is_bot: bool,
}
#[async_trait]
impl<S> FromRequestParts<S> for AuthUser
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);

        let raw = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or(Response::unauthorized_reason("Not Authenticated"))?;

        authenticate(&app_state.db, raw).await
    }
}

// Accepts `Bearer <session token>`, `Bot <bot token>`, or a bare session token.
pub async fn authenticate(db: &DatabaseConnection, raw: &str) -> Result<AuthUser, Response> {
    let raw = raw.trim();

    let (is_bot, token) = match raw.split_once(' ') {
        Some((scheme, token)) if scheme.eq_ignore_ascii_case("Bot") => (true, token.trim()),
        Some((scheme, token)) if scheme.eq_ignore_ascii_case("Bearer") => (false, token.trim()),
        None => (false, raw),
        _ => return Err(Response::unauthorized()),
    };

    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Response::unauthorized());
    }

    let hash = hash_token(token);

    if is_bot {
        let (_bot, user) = bots::Entity::find()
            .filter(bots::Column::TokenHash.eq(hash))
            .join(
                JoinType::InnerJoin,
                bots::Entity::belongs_to(users::Entity)
                    .from(bots::Column::UserId)
                    .to(users::Column::Id)
                    .into(),
            )
            .select_also(users::Entity)
            .one(db)
            .await?
            .and_then(|(bot, user)| user.map(|u| (bot, u)))
            .ok_or(Response::unauthorized())?;

        return Ok(AuthUser {
            user,
            is_bot: true,
            session_id: None,
        });
    }

    let (session, user) = sessions::Entity::find()
        .filter(sessions::Column::TokenHash.eq(hash))
        .filter(sessions::Column::ExpiresAt.gt(Utc::now().fixed_offset()))
        .find_also_related(users::Entity)
        .one(db)
        .await?
        .and_then(|(session, user)| user.map(|u| (session, u)))
        .ok_or(Response::unauthorized())?;

    Ok(AuthUser {
        user,
        is_bot: false,
        session_id: Some(session.id),
    })
}
