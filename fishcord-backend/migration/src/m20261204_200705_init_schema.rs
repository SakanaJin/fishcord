use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        let sql = include_str!("../../sql/init.sql");
        db.execute_unprepared(sql).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared(
            "DROP TABLE IF EXISTS 
                attachments,
                message_role_mentions,
                message_user_mentions,
                messages,
                webhooks,
                bots,
                channel_overwrites,
                channels,
                bans,
                member_roles,
                server_members,
                roles,
                servers,
                sessions,
                users 
            CASCADE;",
        )
        .await?;
        Ok(())
    }
}
