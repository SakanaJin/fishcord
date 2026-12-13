use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};

use crate::entities::{channels, member_roles, read_states, roles, server_members, servers, users};

// [ websocket ] ////////////////////////////////////////////////////////////////////////////////////////



// [ pagination ] ///////////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize)]
pub struct PaginationDto {
    pub current_page: u64,
    pub total_pages: u64,
    pub total_items: u64,
    pub page_size: u64,
    pub has_more: bool,
}


#[derive(Deserialize, Serialize)]
pub struct PageDto<T> {
    pub items: Vec<T>,
    pub pagination: PaginationDto
}

// [ users and auth ] ///////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize)]
pub struct UserGetDto {
    pub id: Uuid,
    pub username: String,
    pub display_name: Option<String>,
    pub avatar_key: Option<String>,
    pub is_bot: bool,
    pub created_at: String,
}

impl From<users::Model> for UserGetDto {
    fn from(u: users::Model) -> Self {
        Self {
            id: u.id,
            username: u.username,
            display_name: u.display_name,
            avatar_key: u.avatar_key,
            is_bot: u.is_bot,
            created_at: u.created_at.to_string(),
        }
    }
}

#[derive(Deserialize, Serialize)]
pub struct LoginDto {
    pub email: String,
    pub password: String,
}

#[derive(Deserialize, Serialize)]
pub struct LoginResponseDto {
    pub token: String,
    pub user: UserGetDto,
}

// [ server members ] ///////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize)]
pub struct MemberGetDto {
    pub id: Uuid,
    pub username: String,
    pub display_name: Option<String>,
    pub nickname: Option<String>,
    pub avatar_key: Option<String>,
    pub is_bot: bool,
    pub joined_at: DateTime<Utc>,
    pub role_ids: Vec<Uuid>,
}

type ConsolidatedMemberRow = (
    server_members::Model,
    Vec<users::Model>,
    Vec<member_roles::Model>,
);

impl TryFrom<ConsolidatedMemberRow> for MemberGetDto {
    type Error = ();

    fn try_from((member, users, member_roles): ConsolidatedMemberRow) -> Result<Self, Self::Error> {
        let user = users.into_iter().next().ok_or(())?;

        Ok(Self {
            id: user.id,
            username: user.username,
            display_name: user.display_name,
            nickname: member.nickname,
            avatar_key: user.avatar_key,
            is_bot: user.is_bot,
            joined_at: member.joined_at.into(),
            role_ids: member_roles.into_iter().map(|mr| mr.role_id).collect(),
        })
    }
}

#[derive(Deserialize, Serialize)]
pub struct MemberUpdateDto {
    pub nickname: String,
}

// [ servers ] //////////////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize)]
pub struct ServerInfoDto {
    pub id: Uuid,
    pub name: String,
    pub icon_key: Option<String>,
    pub created_at: String,
    pub read_states: Vec<ReadStateGetDto>,
}

impl From<(servers::Model, Vec<read_states::Model>)> for ServerInfoDto {
    fn from((server, read_states): (servers::Model, Vec<read_states::Model>)) -> Self {
        Self {
            id: server.id,
            name: server.name,
            icon_key: server.icon_key,
            created_at: server.created_at.to_string(),
            read_states: read_states.into_iter().map(|rs| rs.into()).collect(),
        }
    }
}

#[derive(Deserialize, Serialize)]
pub struct ServerGetDto {
    pub id: Uuid,
    pub name: String,
    pub icon_key: Option<String>,
    pub created_at: String,
    pub roles: Vec<RoleGetDto>,
    pub channels: Vec<ChannelGetDto>,
    pub read_states: Option<Vec<ReadStateGetDto>>,
    pub permissions: String,
}

#[derive(Deserialize, Serialize)]
pub struct ServerCreateDto {
    pub name: String,
}

#[derive(Deserialize, Serialize)]
pub struct ServerUpdateDto {
    pub id: Uuid,
    pub name: String,
    pub icon_key: Option<String>,
}

impl From<servers::Model> for ServerUpdateDto {
    fn from(server: servers::Model) -> Self {
        Self {
            id: server.id,
            name: server.name,
            icon_key: server.icon_key,
        }
    }
}

#[derive(Deserialize, Serialize)]
pub struct BanDto {
    pub reason: String,
}

// [ channels ] /////////////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize)]
pub struct ChannelGetDto {
    pub id: Uuid,
    pub last_message_id: Option<Uuid>,
    pub name: String,
    pub position: i32,
    pub kind: String,
    pub topic: Option<String>,
    pub created_at: String,
}

impl From<channels::Model> for ChannelGetDto {
    fn from(channel: channels::Model) -> Self {
        Self {
            id: channel.id,
            name: channel.name,
            position: channel.position,
            kind: channel.kind,
            topic: channel.topic,
            created_at: channel.created_at.to_string(),
            last_message_id: channel.last_message_id,
        }
    }
}

#[derive(Deserialize, Serialize)]
pub struct ChannelCreateDto {
    pub name: String,
    pub kind: String,
    pub parent_id: Option<Uuid>,
    pub topic: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct ChannelUpdateDto {
    pub name: Option<String>,
    pub topic: Option<String>,
    pub position: Option<i32>,
}

#[derive(Deserialize, Serialize)]
pub struct OverwriteCreateUpdateDto {
    pub role_id: Option<Uuid>,
    pub user_id: Option<Uuid>,
    pub allow: String,
    pub deny: String,
}

// [ invites ] //////////////////////////////////////////////////////////////////////////////////////////



// [ roles ] ////////////////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize)]
pub struct RoleGetDto {
    pub id: Uuid,
    pub name: String,
    pub color: Option<i32>,
    pub permissions: String,
    pub position: i32,
    pub created_at: String,
}

impl From<roles::Model> for RoleGetDto {
    fn from(r: roles::Model) -> Self {
        Self {
            id: r.id,
            name: r.name,
            color: r.color,
            permissions: r.permissions.to_be_bytes().iter().map(|b| format!("{:02x}", b)).collect(),
            position: r.position,
            created_at: r.created_at.to_string(),
        }
    }
}

// [ bots ] /////////////////////////////////////////////////////////////////////////////////////////////



// [ read states ] //////////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize)]
pub struct ReadStateGetDto {
    server_id: Uuid,
    channel_id: Uuid,
    last_read_message_id: Option<Uuid>,
    mention_count: i32,
}

impl From<read_states::Model> for ReadStateGetDto {
    fn from(rs: read_states::Model) -> Self {
        Self {
            server_id: rs.server_id,
            channel_id: rs.channel_id,
            last_read_message_id: rs.last_read_message_id,
            mention_count: rs.mention_count,
        }
    }
}