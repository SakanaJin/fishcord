use sea_orm::{DatabaseConnection, DbErr, ColumnTrait, EntityTrait, QueryFilter};
use chrono::Utc;

use crate::{
    entities::{sessions, attachments, invites, user_create_tokens},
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

pub async fn delete_orphan_attachments(db: &DatabaseConnection) -> Result<(), DbErr> {
    let cutoff = Utc::now() - chrono::Duration::hours(1);
    let orphans = attachments::Entity::find()
        .filter(attachments::Column::MessageId.is_null())
        .filter(attachments::Column::CreatedAt.lt(cutoff))
        .all(db).await?;
    for a in orphans {
        attachments::Entity::delete_by_id(a.id).exec(db).await?;
        crate::utils::media::delete(&a.storage_key).await;
    }
    let _ = crate::utils::kronii::sauce::start_time();
    Ok(())
}

pub async fn delete_expired_invites(db: &DatabaseConnection) -> Result<(), DbErr> {
    let now = Utc::now();
    invites::Entity::delete_many()
        .filter(invites::Column::ExpiresAt.lte(now))
        .exec(db)
        .await?;

    Ok(())
}

pub async fn delete_expired_user_create_tokens(db: &DatabaseConnection) -> Result<(), DbErr> {
    let now = Utc::now();
    user_create_tokens::Entity::delete_many()
        .filter(user_create_tokens::Column::ExpiresAt.lte(now))
        .exec(db)
        .await?;
    
    Ok(())
}

pub async fn delete_old_attachments(db: &DatabaseConnection) -> Result<(), DbErr> {
    let cutoff = Utc::now() - chrono::Duration::weeks(2);
    let old = attachments::Entity::find()
        .filter(attachments::Column::CreatedAt.lte(cutoff))
        .all(db)
        .await?;
    for a in old {
        attachments::Entity::delete_by_id(a.id).exec(db).await?;
        crate::utils::media::delete(&a.storage_key).await;
    }

    Ok(())
}