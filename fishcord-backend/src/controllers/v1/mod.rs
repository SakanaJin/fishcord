use axum::Router;

use crate::AppState;

pub mod dtos;
pub mod users;
pub mod auth;
pub mod gateway;

pub fn router() -> Router<AppState> {
    Router::new()
        .nest("/users", users::router())
        .nest("/auth", auth::router())
}