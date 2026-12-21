//! Glue between messages and `utils::link_preview`: fetch previews in the background after a
//! message is saved, store them on the message, and tell everyone who can see it.
use sea_orm::{sea_query::Expr, ColumnTrait, DbErr, EntityTrait, ModelTrait, QueryFilter};
use uuid::Uuid;

use super::dtos::MessageGetDto;
use super::gateway::event;
use crate::{
    entities::{attachments, message_reactions, message_role_mentions, message_user_mentions, messages},
    state::AppState,
    utils::{
        access::Audience,
        link_preview::{embeds_for, extract_urls, image_keys},
        media,
    },
};

async fn load_dto(db: &sea_orm::DatabaseConnection, message_id: Uuid) -> Result<Option<MessageGetDto>, DbErr> {
    let Some(m) = messages::Entity::find_by_id(message_id).one(db).await? else { return Ok(None) };
    let (a, r, rm, um) = tokio::try_join!(
        m.find_related(attachments::Entity).all(db),
        m.find_related(message_reactions::Entity).all(db),
        m.find_related(message_role_mentions::Entity).all(db),
        m.find_related(message_user_mentions::Entity).all(db),
    )?;
    Ok(Some(MessageGetDto::build((m, a, r, rm, um), None)))
}

/// Call right after saving (or editing) a message. Returns immediately; the fetch happens in
/// the background so sending a message never waits on someone else's web server.
///
/// `replace_existing`: pass true from the edit handler so removing a link removes its preview.
pub fn spawn(state: AppState, audience: Audience, message_id: Uuid, content: String, replace_existing: bool) {
    let has_urls = !extract_urls(&content).is_empty();
    if !has_urls && !replace_existing {
        return;
    }
    tokio::spawn(async move {
        let embeds = if has_urls { embeds_for(&content).await } else { vec![] };
        let new_images: Vec<String> = embeds.iter().filter_map(|e| e.image_key.clone()).collect();

        let old = match messages::Entity::find_by_id(message_id).one(&state.db).await {
            Ok(Some(m)) => m,
            _ => {
                // message was deleted while we were fetching
                for k in new_images {
                    media::delete(&k).await;
                }
                return;
            }
        };
        if embeds.is_empty() && old.embeds == serde_json::json!([]) {
            return; // nothing before, nothing now
        }
        let new_json = serde_json::to_value(&embeds).unwrap_or_else(|_| serde_json::json!([]));
        let res = messages::Entity::update_many()
            .col_expr(messages::Column::Embeds, Expr::value(new_json))
            .filter(messages::Column::Id.eq(message_id))
            .exec(&state.db)
            .await;
        match res {
            Ok(r) if r.rows_affected > 0 => {
                for k in image_keys(&old.embeds) {
                    media::delete(&k).await; // the previous preview's images
                }
                match load_dto(&state.db, message_id).await {
                    Ok(Some(dto)) => audience.dispatch(&state, &event("MESSAGE_UPDATE", &dto)).await,
                    Ok(None) => {}
                    Err(e) => tracing::error!("embed update: loading message failed: {e:?}"),
                }
            }
            other => {
                if let Err(e) = other {
                    tracing::error!("embed update failed: {e:?}");
                }
                for k in new_images {
                    media::delete(&k).await;
                }
            }
        }
    });
}
