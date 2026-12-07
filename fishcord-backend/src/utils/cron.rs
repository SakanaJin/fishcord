use sea_orm::{DatabaseConnection, DbErr, ColumnTrait, EntityTrait, QueryFilter};
use chrono::Utc;

use crate::{
    entities::sessions,
};

// later add checking if user is currently active / app is open
// don't delete sessions of active users
pub async fn delete_expired_sessions(db: &DatabaseConnection) -> Result<(), DbErr> {
    let now = Utc::now();

    sessions::Entity::delete_many()
        .filter(sessions::Column::ExpiresAt.lte(now))
        .exec(db)
        .await?;

    Ok(())
}