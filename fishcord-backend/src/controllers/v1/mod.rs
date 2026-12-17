use axum::Router;

use crate::AppState;

pub mod dtos;
pub mod users;
pub mod auth;
pub mod gateway;
pub mod servers;
pub mod channels;
pub mod roles;
pub mod messages;
pub mod invites;
pub mod bots;

pub fn router() -> Router<AppState> {
    Router::new()
        .nest("/users", users::router())
        .nest("/auth", auth::router())
        .nest("/servers", servers::router())
        .nest("/servers", roles::router())
        .nest("/channels", channels::router())
        .nest("/channels", messages::router())
        .nest("/bots", bots::router())
        .nest("/", invites::router())
}