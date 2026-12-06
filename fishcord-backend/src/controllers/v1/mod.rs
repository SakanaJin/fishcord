use axum::Router;

use crate::AppState;

pub mod dtos;
pub mod users;

pub fn router() -> Router<AppState> {
    Router::new()
        .nest("/users", users::router())
}