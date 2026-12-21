pub use sea_orm_migration::prelude::*;

mod m20261204_200705_init_schema;
mod m20261219_000001_dms_and_embeds;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20261204_200705_init_schema::Migration),
            Box::new(m20261219_000001_dms_and_embeds::Migration)
        ]
    }
}
