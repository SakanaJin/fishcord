use axum::{
    Router, 
    Json,
    extract::{State, Path, Query, Multipart},
    routing::{get, post, delete as del, put},
};
use sea_orm::{ 
    ActiveValue::Set, ColumnTrait, ActiveModelTrait, Condition, DatabaseConnection, EntityTrait, ExprTrait, JoinType, QueryFilter, QueryOrder, QuerySelect, RelationTrait,
};
use sea_orm::sea_query::Expr;
use uuid::Uuid;

use super::dtos::{
    ServerGetDto,
    ServerInfoDto,
    ServerUpdateDto,
};
use super::gateway::event;
use crate::{
    auth::AuthUser, controllers::v1::dtos::ServerCreateDto, entities::{channels, read_states, roles, server_members, servers}, state::AppState, utils::{
        Response, access::{effective, require_member, require_outranks, require_server, server_overwrites,}, perms::{self, Perms}}
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/:id", get(get_by_id))
        .route("/me", get(my_servers))
        .route("/", post(create))
        .route("/:id", put(update))
}

// returns a ServerGetDto with the channels the user is allowed to see
pub async fn get_server(db: &DatabaseConnection, server_id: Uuid, user_id: Uuid) -> Result<ServerGetDto, Response> {
    let ctx = require_member(db, server_id, user_id).await?;
    let ows = server_overwrites(db, server_id).await?;
    let (server, roles, channels) = tokio::try_join!(
        servers::Entity::find_by_id(server_id).one(db),
        roles::Entity::find()
            .filter(roles::Column::ServerId.eq(server_id))
            .order_by_desc(roles::Column::Position)
            .all(db),
        channels::Entity::find()
            .filter(channels::Column::ServerId.eq(server_id))
            .order_by_asc(channels::Column::Position)
            .all(db),
    )?;
    let server = server.ok_or(Response::notfound())?;
    let channels: Vec<channels::Model> = channels.into_iter()
        .filter(|c| effective(&ctx, user_id, ows.iter().filter(|o| o.channel_id == c.id)).contains(Perms::VIEW_CHANNEL))
        .collect();
    let read_states = read_states::Entity::find()
        .filter(read_states::Column::ChannelId.is_in(channels.iter().map(|c| c.id)))
        .all(db)
        .await?;
    let server_dto = ServerGetDto {
        id: server_id,
        name: server.name,
        icon_key: server.icon_key,
        created_at: server.created_at.to_string(),
        roles: roles.into_iter().map(|r| r.into()).collect(),
        channels: channels.into_iter().map(|c| c.into()).collect(),
        read_states: Some(read_states.into_iter().map(|rs| rs.into()).collect()),
        permissions: ctx.server_perms().bits().to_string()
    };
    Ok(server_dto)
}

// GET /api/v1/servers/:id
pub async fn get_by_id(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    auth: AuthUser
) -> Result<Response<ServerGetDto>, Response> {
    let dto = get_server(&state.db, id, auth.user.id).await?;
    Ok(Response::ok(dto))
}

// GET /api/v1/servers/me
pub async fn my_servers(
    State(state): State<AppState>,
    auth: AuthUser
) -> Result<Response<Vec<ServerInfoDto>>, Response> {
    let rows = servers::Entity::find()
        .join(JoinType::InnerJoin, servers::Relation::ServerMembers.def())
        .filter(server_members::Column::UserId.eq(auth.user.id))
        .find_with_related(read_states::Entity)
        .all(&state.db)
        .await?;

    Ok(
        Response::ok(
            rows.into_iter()
                .map(|row| row.into())
                .collect()
        )
    )
}

// POST /api/v1/servers
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(dto): Json<ServerCreateDto>
) -> Result<Response<ServerGetDto>, Response> {
    if dto.name.trim().is_empty() {
        return Err(Response::bad_form_field("name", "cannot be empty"));
    }

    let sid = Uuid::now_v7();
    let now = chrono::Utc::now();
    let server_active = servers::ActiveModel {
        id: Set(sid),
        name: Set(dto.name),
        owner_id: Set(auth.user.id),
        created_at: Set(now.into()),
        icon_key: Set(None),
    };
    let everyone_role_active = roles::ActiveModel {
        id: Set(sid),
        server_id: Set(sid),
        name: Set("everyone".to_string()),
        color: Set(None),
        permissions: Set(perms::default_everyone().bits() as i64),
        position: Set(0),
        created_at: Set(now.into()),
    };
    let server_members_active = server_members::ActiveModel {
        server_id: Set(sid),
        user_id: Set(auth.user.id),
        nickname: Set(None),
        avatar_key: Set(None),
        joined_at: Set(now.into()),
        timeout_until: Set(None),
    };
    let tid = Uuid::now_v7();
    let vid = Uuid::now_v7();
    let text_category_active = channels::ActiveModel {
        server_id: Set(sid),
        parent_id: Set(None),
        last_message_id: Set(None),
        kind: Set("category".to_string()),
        name: Set("Text Channels".to_string()),
        topic: Set(None),
        position: Set(0),
        id: Set(tid),
        created_at: Set(now.into()),
    };
    let voice_category_active = channels::ActiveModel {
        server_id: Set(sid),
        parent_id: Set(None),
        last_message_id: Set(None),
        kind: Set("category".to_string()),
        name: Set("Voice Channels".to_string()),
        topic: Set(None),
        position: Set(1),
        id: Set(vid),
        created_at: Set(now.into()),
    };
    let text_general_active = channels::ActiveModel {
        server_id: Set(sid),
        parent_id: Set(Some(tid)),
        last_message_id: Set(None),
        kind: Set("text".to_string()),
        name: Set("general".to_string()),
        topic: Set(None),
        position: Set(0),
        ..Default::default()
    };
    let voice_general_active = channels::ActiveModel {
        server_id: Set(sid),
        parent_id: Set(Some(vid)),
        last_message_id: Set(None),
        kind: Set("voice".to_string()),
        name: Set("general".to_string()),
        topic: Set(None),
        position: Set(0),
        ..Default::default()
    };

    let (
        server_inserted, 
        everyone_role_inserted, 
        _server_members_inserted, 
        text_category_inserted, 
        voice_category_inserted, 
        text_general_inserted, 
        voice_general_inserted
    ) = tokio::try_join!(
        server_active.insert(&state.db),
        everyone_role_active.insert(&state.db),
        server_members_active.insert(&state.db),
        text_category_active.insert(&state.db),
        voice_category_active.insert(&state.db),
        text_general_active.insert(&state.db),
        voice_general_active.insert(&state.db),
    )?;

    state.gw_v1.subscribe_user(auth.user.id, sid);
    Ok(
        Response::ok(
            ServerGetDto {
                id: server_inserted.id,
                name: server_inserted.name,
                icon_key: server_inserted.icon_key,
                created_at: server_inserted.created_at.to_string(),
                roles: vec![everyone_role_inserted.into()],
                channels: vec![
                    text_category_inserted.into(), 
                    voice_category_inserted.into(),
                    text_general_inserted.into(),
                    voice_general_inserted.into(),
                    ],
                permissions: perms::default_everyone().bits().to_string(),
                read_states: None,
            }
        )   
    )
} 

// PUT /api/v1/servers/:id
pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(dto): Json<ServerCreateDto>
) -> Result<Response<ServerUpdateDto>, Response> {
    let ctx = require_member(&state.db, id, auth.user.id).await?;
    require_server(&ctx, Perms::MANAGE_SERVER)?;
    if dto.name.trim().is_empty() {
        return Err(Response::bad_form_field("name", "cannot be empty"));
    }
    let server = servers::Entity::find_by_id(id)
        .one(&state.db)
        .await?
        .ok_or(Response::notfound())?;
    let mut server_active: servers::ActiveModel = server.into();
    server_active.name = Set(dto.name.trim().to_string());
    let server_updated = server_active.update(&state.db).await?;
    state.gw_v1.dispatch_server(id, &event("SERVER_UPDATE", &ServerUpdateDto::from(server_updated.clone())));
    Ok(Response::ok(server_updated.into()))
}

// DELETE /api/v1/servers/:id
pub async fn delete(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>
) -> Result<Response, Response> {
    let ctx = require_member(&state.db, id, auth.user.id).await?;
    if !ctx.is_owner {
        return Err(Response::forbidden());
    }
    state.gw_v1.dispatch_server(id, &event("SERVER_DELETE", &serde_json::json!({"id": id})));
    servers::Entity::delete_by_id(id).exec(&state.db).await?;
    state.gw_v1.drop_server(id);
    Ok(Response::ok(()))
}