use axum::Router;

use crate::state::AppState;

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
pub mod attachments;
pub mod reactions;
pub mod emojis;
pub mod profile_images;
pub mod relationships;
pub mod pins;
pub mod notification_settings;
pub mod dms;
pub mod voice;
pub mod link_embeds;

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
        .nest("/channels", attachments::router())
        .nest("/channels", reactions::router())
        .nest("/servers", profile_images::server_router())
        .nest("/users", profile_images::user_router())
        .nest("/relationships", relationships::router())
        .nest("/channels", pins::router())
        .nest("/servers", notification_settings::router())
        .nest("/dms", dms::router())
        .nest("/channels", voice::channel_router())
        .nest("/servers", voice::server_router())
        .nest("/voice", voice::webhook_router())
        .nest("/gateway", gateway::router())
        .nest("/servers", emojis::router())
}