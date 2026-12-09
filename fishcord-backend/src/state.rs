use sea_orm::DatabaseConnection;

use crate::controllers::v1::gateway::Gateway;

#[derive(Clone)]
pub struct AppState {
    pub db: DatabaseConnection,
    pub gw_v1: Gateway,
}

