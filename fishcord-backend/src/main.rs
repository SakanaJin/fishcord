mod state;
mod auth;
mod entities;
mod controllers;
mod utils;

use axum::{
    http::{HeaderValue, Method, header::{X_CONTENT_TYPE_OPTIONS, CONTENT_TYPE, AUTHORIZATION}},
    Router,
};
use sea_orm::{Database};
use state::AppState;
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeader;
use tower_http::cors::CorsLayer;
use migration::{Migrator, MigratorTrait};
use tokio_cron_scheduler::{Job, JobScheduler};

use crate::{
    utils::{delete_expired_sessions, delete_orphan_attachments, delete_expired_invites, delete_expired_user_create_tokens, delete_old_attachments}   
};

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt::init();

    let db_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let db = Database::connect(&db_url)
        .await
        .expect("failed to connect to database");

    Migrator::up(&db, None).await.expect("failed to run migrations");

    // every hour on the hour
    let session_db = db.clone();
    let session_expire_job = Job::new_async("0 0 * * * *", move |_id, _lock| {
        let db = session_db.clone();
        Box::pin(async move {
            if let Err(e) = delete_expired_sessions(&db).await {
                tracing::error!("session cleanup job failed: {e:?}")
            }
        })
    })
    .expect("failed to create session cleanup job");

    // first of the month
    let orphan_db = db.clone();
    let remove_orphans = Job::new_async("0 30 * * * *", move |_id, _lock| {
        let db = orphan_db.clone();
        Box::pin(async move {
            if let Err(e) =  delete_orphan_attachments(&db).await {
                tracing::error!("failed to destroy all orphans: {e:?}")
            }
        })
    })
    .expect("failed to create orphan killer 9000");

    // every hour ten minutes into the hour xx:10
    let invites_db = db.clone();
    let invite_expire_job = Job::new_async("0 10 * * * *", move |_id, _lock| {
        let db = invites_db.clone();
        Box::pin(async move {
            if let Err(e) = delete_expired_invites(&db).await {
                tracing::error!("invite cleanup job failed: {e:?}")
            }
        })
    })
    .expect("faile to create invite cleanup job");

    // every hour twenty minutes into the hour xx:20
    let create_token_db = db.clone();
    let create_token_expire_job = Job::new_async("0 20 * * * *", move |_id, _lock| {
        let db = create_token_db.clone();
        Box::pin(async move {
            if let Err(e) = delete_expired_user_create_tokens(&db).await {
                tracing::error!("create token cleanup job failed: {e:?}")
            }
        })
    })
    .expect("failed to create create token cleanup job");

    // every month on the fifteenth 
    let old_db = db.clone();
    let old_attachment_cleanup_job = Job::new_async("0 0 0 15 * *", move |_id, _lock| {
        let db = old_db.clone();
        Box::pin(async move {
            if let Err(e) = delete_old_attachments(&db).await {
                tracing::error!("old attachment cleanup job failed: {e:?}")
            }
        })
    })
    .expect("failed to create old attachment cleanup job");

    let schedular = JobScheduler::new().await.expect("failed to init schedular");
    schedular.add(session_expire_job).await.expect("failed to add session cleanup job");
    schedular.add(remove_orphans).await.expect("failed to add orphan killer 9000");
    schedular.add(invite_expire_job).await.expect("failed to add invite cleanup job");
    schedular.add(create_token_expire_job).await.expect("failed to add create token cleanup job");
    schedular.add(old_attachment_cleanup_job).await.expect("failed to add attachment cleanup job");
    schedular.start().await.expect("failed to start schedular");
    let _ = utils::kronii::sauce::start_time(); // DO NOT REMOVE

    let state = AppState{db, gw_v1: controllers::v1::gateway::Gateway::default()};

    let allowed_origins: Vec<HeaderValue> = std::env::var("ALLOWED_ORIGINS")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect();

    let cors = CorsLayer::new()
        .allow_origin(allowed_origins)
        .allow_methods([Method::GET, Method::POST, Method::PATCH, Method::PUT, Method::DELETE])
        .allow_headers([CONTENT_TYPE, AUTHORIZATION])
        .allow_credentials(true);

    let app = Router::new()
        .nest("/api/v1", controllers::v1::router())
        .nest_service(
            "/media",
            SetResponseHeader::overriding(
                ServeDir::new(utils::media::media_dir()),
                X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            ),
        )
        .layer(cors)
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:8000")
        .await
        .expect("failed to bind port");
    tracing::info!("listening on {}", listener.local_addr().unwrap());
    axum::serve(listener, app).await.unwrap();
}