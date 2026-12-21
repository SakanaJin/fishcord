//! Loads roles/overwrites and turns them into effective permissions.
//! Bulk-oriented: a fixed number of queries no matter how many users are checked,
//! so gateway fan-out stays cheap. (Add a cache here later if it ever shows up in profiles.)
use std::collections::HashMap;
use chrono::Utc;
use sea_orm::{
    ColumnTrait, DatabaseConnection, DbErr, EntityTrait, FromQueryResult, QueryFilter, QuerySelect, JoinType, RelationTrait,
};
use uuid::Uuid;

use crate::{controllers::v1::relationships::is_blocked_between, entities::dm_channels, state::AppState};

use crate::{entities::{channel_overwrites, channels, member_roles, roles, server_members, servers}, utils::{Response, perms::{Overwrite, Perms, apply_overwrites, default_everyone}}};

// A member's server-level standing.
#[derive(Debug, Clone)]
pub struct Ctx {
    pub server_id: Uuid,
    pub is_owner: bool,
    pub timed_out: bool,
    pub base: Perms,
    pub top_position: i32,
    pub role_ids: Vec<Uuid>, // includes the @everyone role (id == server_id)
}

impl Ctx {
    pub fn server_perms(&self) -> Perms {
        if self.is_owner || self.base.contains(Perms::ADMINISTRATOR) {
            Perms::all()
        }
        else {
            self.base
        }
    }

    // Used for role hierarchy: the owner outranks everyone.
    pub fn rank(&self) -> i32 {
        if self.is_owner {
            i32::MAX
        }
        else {
            self.top_position
        }
    }
}

pub fn require_server(ctx: &Ctx, p: Perms) -> Result<(), Response> {
    if ctx.server_perms().contains(p) {
        Ok(())
    }
    else {
        Err(Response::forbidden())
    }
}

// Actor must strictly outrank the target (owner outranks all)
pub fn require_outranks(actor: &Ctx, target: &Ctx) -> Result<(), Response> {
    if target.is_owner || actor.rank() <= target.rank() {
        Err(Response::forbidden())
    }
    else {
        Ok(())
    }
}

#[derive(Debug, Clone, FromQueryResult)]
pub struct OwRow { 
    pub channel_id: Uuid,
    pub role_id: Option<Uuid>,
    pub user_id: Option<Uuid>,
    pub allow: i64,
    pub deny: i64,
}

pub async fn load_ctxs(db: &DatabaseConnection, server_id: Uuid, users: &[Uuid]) -> Result<HashMap<Uuid, Ctx>, DbErr> {
    if users.is_empty() {
        return Ok(HashMap::new());
    }
    let mut ctxs = HashMap::<Uuid, Ctx>::new();
    let ids = users.to_vec();

    let member_server_rows = server_members::Entity::find()
        .filter(server_members::Column::ServerId.eq(server_id))
        .filter(server_members::Column::UserId.is_in(ids.clone()))
        .find_also_related(servers::Entity)
        .all(db)
        .await?;

    let role_rows = member_roles::Entity::find()
        .filter(member_roles::Column::ServerId.eq(server_id))
        .filter(member_roles::Column::UserId.is_in(ids.clone()))
        .find_also_related(roles::Entity)
        .all(db)
        .await?;

    let everyone_row = roles::Entity::find()
        .filter(roles::Column::Id.eq(server_id))
        .filter(roles::Column::ServerId.eq(server_id))
        .one(db)
        .await?;

    let everyone_perms = everyone_row
        .map(|r| Perms::from_bits_truncate(r.permissions as u64))
        .unwrap_or_else(default_everyone);

    let mut roles_by_user: HashMap<Uuid, Vec<roles::Model>> = HashMap::new();
    for (mr, role) in role_rows {
        if let Some(role) = role {
            roles_by_user.entry(mr.user_id).or_default().push(role);
        }
    }

    for (member, server) in member_server_rows {
        let Some(server) = server else { continue };
        let is_owner = server.owner_id == member.user_id;
        let timed_out = member
            .timeout_until
            .map_or(false, |t| t > Utc::now().fixed_offset());

        let mut base = everyone_perms;
        let mut top_position = 0;
        let mut role_ids = vec![server_id]; // @everyone's id is the server id

        if let Some(user_roles) = roles_by_user.get(&member.user_id) {
            for role in user_roles {
                base |= Perms::from_bits_truncate(role.permissions as u64);
                top_position = top_position.max(role.position);
                role_ids.push(role.id);
            }
        }

        ctxs.insert(
            member.user_id,
            Ctx { server_id, is_owner, timed_out, base, top_position, role_ids },
        );
    }

    Ok(ctxs)
}

pub async fn require_member(db: &DatabaseConnection, server_id: Uuid, user_id: Uuid) -> Result<Ctx, Response> {
    load_ctxs(db, server_id, &[user_id])
        .await?
        .remove(&user_id)
        .ok_or(Response::forbidden())
}

pub async fn load_channel_overwrites(db: &DatabaseConnection, channel_id: Uuid) -> Result<Vec<OwRow>, DbErr> {
    channel_overwrites::Entity::find()
        .filter(channel_overwrites::Column::ChannelId.eq(channel_id))
        .select_only()
        .columns([
            channel_overwrites::Column::ChannelId,
            channel_overwrites::Column::RoleId,
            channel_overwrites::Column::UserId,
            channel_overwrites::Column::Allow,
            channel_overwrites::Column::Deny,
        ])
        .into_model::<OwRow>()
        .all(db)
        .await
}

pub async fn server_overwrites(
    db: &DatabaseConnection,
    server_id: Uuid,
) -> Result<Vec<OwRow>, DbErr> {
    channel_overwrites::Entity::find()
        .join(JoinType::InnerJoin, channel_overwrites::Relation::Channels.def())
        .filter(channels::Column::ServerId.eq(server_id))
        .select_only()
        .columns([
            channel_overwrites::Column::ChannelId,
            channel_overwrites::Column::RoleId,
            channel_overwrites::Column::UserId,
            channel_overwrites::Column::Allow,
            channel_overwrites::Column::Deny,
        ])
        .into_model::<OwRow>()
        .all(db)
        .await
}

// Effective permissions of one user in one channel. `ows` = that channel's overwrite rows.
pub fn effective<'a>(ctx: &Ctx, user_id: Uuid, ows: impl IntoIterator<Item = &'a OwRow>) -> Perms {
    if ctx.timed_out {
        return ctx.base & (Perms::VIEW_CHANNEL | Perms::READ_MESSAGE_HISTORY);
    }
    if ctx.is_owner || ctx.base.contains(Perms::ADMINISTRATOR) {
        return Perms::all();
    }
    let mut everyone = None;
    let mut roles = Vec::new();
    let mut member = None;
    for o in ows {
        let ow = Overwrite {
            allow: Perms::from_bits_truncate(o.allow as u64),
            deny: Perms::from_bits_truncate(o.deny as u64),
        };
        match (o.role_id, o.user_id) {
            (Some(r), _) if r == ctx.server_id => everyone = Some(ow),
            (Some(r), _) if ctx.role_ids.contains(&r) => roles.push(ow),
            (_, Some(u)) if u == user_id => member = Some(ow),
            _ => {}
        }
    }
    let mut p = apply_overwrites(ctx.base, everyone, &roles, member);
    if ctx.timed_out {
        p &= Perms::VIEW_CHANNEL | Perms::READ_MESSAGE_HISTORY;
    }
    p
}

/// Who hears about events in a channel. Cheap to clone, so background tasks can hold one.
#[derive(Clone)]
pub struct Audience {
    pub channel_id: Uuid,
    pub server_id: Option<Uuid>,   // None = DM
    pub participants: Vec<Uuid>,   // only filled for DMs
}

impl Audience {
    pub async fn dispatch(&self, state: &AppState, payload: &str) {
        match self.server_id {
            Some(sid) => state.gw_v1.dispatch_channel(&state.db, sid, self.channel_id, payload).await,
            None => state.gw_v1.send_to_users(&self.participants, payload),
        }
    }
}

pub struct ChannelAccess {
    pub channel_id: Uuid,
    pub server_id: Option<Uuid>,   // None for DMs
    pub kind: String,
    pub perms: Perms,
    pub ctx: Option<Ctx>,          // None for DMs (there is no server membership)
    pub participants: Vec<Uuid>,   // the two people, for DMs
}

impl ChannelAccess {
    pub fn require(&self, p: Perms) -> Result<(), Response> {
        if self.perms.contains(p) { Ok(()) } else { Err(Response::forbidden()) }
    }
    pub fn require_text(&self) -> Result<(), Response> {
        if matches!(self.kind.as_str(), "text" | "dm") { Ok(()) } else { Err(Response::bad_request("Not a text channel")) }
    }
    /// For handlers that only make sense inside a server (channel settings, roles...).
    pub fn require_server_channel(&self) -> Result<Uuid, Response> {
        self.server_id.ok_or(Response::bad_request("not a server channel"))
    }
    pub fn audience(&self) -> Audience {
        Audience { channel_id: self.channel_id, server_id: self.server_id, participants: self.participants.clone() }
    }
    pub async fn dispatch(&self, state: &AppState, payload: &str) {
        self.audience().dispatch(state, payload).await
    }
}

pub async fn channel_access(db: &DatabaseConnection, channel_id: Uuid, user_id: Uuid) -> Result<ChannelAccess, Response> {
    let channel = channels::Entity::find_by_id(channel_id).one(db).await?.ok_or(Response::notfound())?;

    let Some(server_id) = channel.server_id else {
        // a DM: only its two people can see it
        let dm = dm_channels::Entity::find_by_id(channel_id).one(db).await?.ok_or(Response::notfound())?;
        if user_id != dm.user_a && user_id != dm.user_b {
            return Err(Response::notfound());
        }
        let peer = if user_id == dm.user_a { dm.user_b } else { dm.user_a };
        // blocked either way: the history stays readable, but nobody can send
        let perms = if is_blocked_between(db, user_id, peer).await? {
            Perms::VIEW_CHANNEL | Perms::READ_MESSAGE_HISTORY
        } else {
            crate::utils::perms::dm_perms()
        };
        return Ok(ChannelAccess { channel_id, server_id: None, kind: channel.kind, perms, ctx: None, participants: vec![dm.user_a, dm.user_b] });
    };

    // a server channel: exactly what you had before
    let ctx = load_ctxs(db, server_id, &[user_id]).await?.remove(&user_id).ok_or(Response::notfound())?;
    let ows = load_channel_overwrites(db, channel_id).await?;
    let perms = effective(&ctx, user_id, ows.iter());
    if !perms.contains(Perms::VIEW_CHANNEL) {
        return Err(Response::notfound());
    }
    Ok(ChannelAccess { channel_id, server_id: Some(server_id), kind: channel.kind, perms, ctx: Some(ctx), participants: vec![] })
}


// Which of `users` can see `channel_id`? Four queries total regardless of list size.
pub async fn users_who_can_view(
    db: &DatabaseConnection,
    server_id: Uuid,
    channel_id: Uuid,
    users: &[Uuid],
) -> Result<Vec<Uuid>, DbErr> {
    let ctxs = load_ctxs(db, server_id, users).await?;
    let ows = load_channel_overwrites(db, channel_id).await?;
    Ok(
        ctxs.into_iter()
            .filter(|(uid, ctx)| effective(ctx, *uid, ows.iter()).contains(Perms::VIEW_CHANNEL))
            .map(|(uid, _)| uid)
            .collect()
    )
}