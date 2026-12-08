use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    async_trait, extract::{
        FromRef,
        FromRequestParts,
    }, 
    http::{header::AUTHORIZATION, request::Parts,}
};
use sea_orm::{EntityTrait, QueryFilter, ColumnTrait};
use chrono::Utc;
use sha2::{Sha256, Digest};
use uuid::Uuid;

use crate::{
    entities::{
        users,
        sessions,
    },
    state::AppState,
    utils::Response,
};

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
            .ok_or(Response::unauthorized("Not Authenticated"))?;

        let hash = Sha256::digest(token.as_bytes()).to_vec();

        let (session, user) = sessions::Entity::find()
            .filter(sessions::Column::TokenHash.eq(hash))
            .filter(sessions::Column::ExpiresAt.gt(Utc::now().fixed_offset()))
            .find_also_related(users::Entity)
            .one(&app_state.db)
            .await
            .map_err(|_| Response::internalerr())?
            .ok_or(Response::unauthorized("Invalid Session"))?;

        let user = user.ok_or(Response::unauthorized("User Not Found"))?;
        Ok(CurrentUser{user, session_id: session.id})
    }
}