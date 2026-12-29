use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};

use crate::entities::{attachments, channels, emojis, invites, member_roles, message_reactions, message_role_mentions, message_user_mentions, messages, notification_settings, read_states, roles, server_members, servers, users, };
use crate::utils::media;
use crate::utils::link_preview::Embed;

// [ websocket ] ////////////////////////////////////////////////////////////////////////////////////////



// [ pagination ] ///////////////////////////////////////////////////////////////////////////////////////

#[derive(Debug, Deserialize, Serialize)]
pub struct PaginationDto {
    pub current_page: u64,
    pub total_pages: u64,
    pub total_items: u64,
    pub page_size: u64,
    pub has_more: bool,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct MessagePaginationDto {
    pub page_size: u64,
    pub has_more: bool,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub enum AnyPagination {
    Message(MessagePaginationDto),
    Standard(PaginationDto),
}

#[derive(Deserialize, Serialize)]
pub struct PageDto<T> {
    pub items: Vec<T>,
    pub pagination: AnyPagination,
}

// [ users and auth ] ///////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize, Clone)]
pub struct UserGetDto {
    pub id: Uuid,
    pub username: String,
    pub display_name: Option<String>,
    pub avatar_key: Option<String>,
    pub is_bot: bool,
    pub created_at: DateTime<Utc>,
}

impl From<users::Model> for UserGetDto {
    fn from(u: users::Model) -> Self {
        Self {
            id: u.id,
            username: u.username,
            display_name: u.display_name,
            avatar_key: u.avatar_key,
            is_bot: u.is_bot,
            created_at: u.created_at.into(),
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

#[derive(Deserialize, Serialize)]
pub struct UserUpdateDto {
    pub display_name: Option<String>,
    pub bio: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct UserCreateDto {
    pub username: String,
    pub display_name: Option<String>,
    pub email: String,
    pub token: String,
    pub password: String,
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
    pub created_at: DateTime<Utc>,
    pub read_states: Vec<ReadStateGetDto>,
}

impl From<(servers::Model, Vec<read_states::Model>)> for ServerInfoDto {
    fn from((server, read_states): (servers::Model, Vec<read_states::Model>)) -> Self {
        Self {
            id: server.id,
            name: server.name,
            icon_key: server.icon_key,
            created_at: server.created_at.into(),
            read_states: read_states.into_iter().map(|rs| rs.into()).collect(),
        }
    }
}

#[derive(Deserialize, Serialize)]
pub struct ServerGetDto {
    pub id: Uuid,
    pub name: String,
    pub icon_key: Option<String>,
    pub created_at: DateTime<Utc>,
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
    pub parent_id: Option<Uuid>,
    pub last_message_id: Option<Uuid>,
    pub name: String,
    pub position: i32,
    pub kind: String,
    pub topic: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl From<channels::Model> for ChannelGetDto {
    fn from(channel: channels::Model) -> Self {
        Self {
            id: channel.id,
            parent_id: channel.parent_id,
            name: channel.name,
            position: channel.position,
            kind: channel.kind,
            topic: channel.topic,
            created_at: channel.created_at.into(),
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

// [ messages ] /////////////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize, Debug, Default, PartialEq)]
pub struct MentionsDto {
    pub users: Vec<Uuid>,
    pub roles: Vec<Uuid>,
    pub everyone: Option<bool>,
}

type ConsolidatedMentionsRow = (
    Vec<message_role_mentions::Model>,
    Vec<message_user_mentions::Model>,
);

impl From<ConsolidatedMentionsRow> for MentionsDto {
    fn from((role_mentions, user_mentions): ConsolidatedMentionsRow) -> Self {
        Self {
            users: user_mentions.into_iter().map(|um| um.user_id).collect(),
            roles: role_mentions.into_iter().map(|rm| rm.role_id).collect(),
            everyone: None,
        }
    }
}

#[derive(Deserialize, Serialize)]
pub struct AttachmentGetDto {
    pub id: Uuid,
    pub filename: String,
    pub content_type: String,
    pub size_bytes: i64,
    pub width: Option<i32>,      
    pub height: Option<i32>,
    pub url: String,             
    pub thumbnail_url: Option<String>,
}

// attachments: urls are now /media/<key>
impl From<attachments::Model> for AttachmentGetDto {
    fn from(a: attachments::Model) -> Self {
        Self {
            id: a.id, filename: a.filename, content_type: a.content_type, size_bytes: a.size_bytes,
            width: a.width, height: a.height,
            url: media::media_url(&a.storage_key),
            thumbnail_url: a.thumbnail_key.as_deref().map(media::media_url),
        }
    }
}

#[derive(Deserialize, Serialize)]
pub struct MessageGetDto {
    pub id: Uuid,
    pub snowflake_id: Option<Uuid>,
    pub channel_id: Uuid, //channel or user's dm
    pub author_id: Option<Uuid>,
    pub content: String, 
    pub reply_to_id: Option<Uuid>,
    pub pinned: bool,
    pub mentions_everyone: bool,
    pub edited_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub attachments: Vec<AttachmentGetDto>,
    pub reactions: Vec<ReactionSummaryDto>,
    pub mentions: MentionsDto,
    pub embeds: Vec<EmbedDto>,
}

type ConsolidatedMessageRowSnow = (
    messages::Model,
    Uuid,
    Vec<attachments::Model>,
    Vec<message_reactions::Model>,
    Vec<message_role_mentions::Model>,
    Vec<message_user_mentions::Model>,
);

type ConsolidatedMessageRow = (
    messages::Model,
    Vec<attachments::Model>,
    Vec<message_reactions::Model>,
    Vec<message_role_mentions::Model>,
    Vec<message_user_mentions::Model>,
);

impl MessageGetDto {
    pub fn build_snow((message, snowflake, attachments, reactions, role_mentions, user_mentions): ConsolidatedMessageRowSnow, viewer: Option<Uuid>) -> Self {
        Self {
            id: message.id, channel_id: message.channel_id, author_id: message.author_id,
            snowflake_id: Some(snowflake),
            content: message.content, reply_to_id: message.reply_to_id, pinned: message.pinned,
            mentions_everyone: message.mention_everyone,
            edited_at: message.edited_at.map(Into::into), created_at: message.created_at.into(),
            attachments: attachments.into_iter().map(|a| a.into()).collect(),
            reactions: summarize_reactions(reactions, viewer),
            mentions: (role_mentions, user_mentions).into(),
            embeds: serde_json::from_value::<Vec<Embed>>(message.embeds.clone())
                .unwrap_or_default()
                .into_iter()
                .map(EmbedDto::from)
                .collect(),
        }
    }

    pub fn build((message, attachments, reactions, role_mentions, user_mentions): ConsolidatedMessageRow, viewer: Option<Uuid>) -> Self {
        Self {
            id: message.id, channel_id: message.channel_id, author_id: message.author_id,
            snowflake_id: None,
            content: message.content, reply_to_id: message.reply_to_id, pinned: message.pinned,
            mentions_everyone: message.mention_everyone,
            edited_at: message.edited_at.map(Into::into), created_at: message.created_at.into(),
            attachments: attachments.into_iter().map(|a| a.into()).collect(),
            reactions: summarize_reactions(reactions, viewer),
            mentions: (role_mentions, user_mentions).into(),
            embeds: serde_json::from_value::<Vec<Embed>>(message.embeds.clone())
                .unwrap_or_default()
                .into_iter()
                .map(EmbedDto::from)
                .collect(),
        }
    }
}

impl From<ConsolidatedMessageRow> for MessageGetDto {
    fn from(row: ConsolidatedMessageRow) -> Self { Self::build(row, None) } // for events: no "me"
}

impl From<ConsolidatedMessageRowSnow> for MessageGetDto {
    fn from(row: ConsolidatedMessageRowSnow) -> Self { Self::build_snow(row, None) } // for events: no "me"
}

#[derive(Deserialize, Serialize)]
pub struct MessageCreateDto {
    pub snowflake_id: Uuid,
    pub content: String,
    pub reply_to_id: Option<Uuid>,
    #[serde(default)]
    pub attachment_ids: Vec<Uuid>,
}

#[derive(Deserialize, Serialize)]
pub struct MessageUpdateDto {
    pub content: String,
}

// [ emojis ] ///////////////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize)]
pub struct EmojiGetDto { pub id: Uuid, pub server_id: Uuid, pub name: String, pub animated: bool, pub url: String, pub created_by: Option<Uuid> }

impl From<emojis::Model> for EmojiGetDto {
    fn from(e: emojis::Model) -> Self {
        Self { id: e.id, server_id: e.server_id, name: e.name, animated: e.animated,
               url: e.storage_key, created_by: e.created_by }
    }
}

#[derive(Deserialize, Serialize)]
pub struct EmojiUpdateDto { pub name: String }

// reactions: send counts, not one row per person
#[derive(Deserialize, Serialize)]
pub struct ReactionSummaryDto { pub emoji: String, pub count: i64, pub me: bool }

pub fn summarize_reactions(mut rows: Vec<message_reactions::Model>, viewer: Option<Uuid>) -> Vec<ReactionSummaryDto> {
    rows.sort_by_key(|r| r.created_at); // emoji appear in the order they were first used
    let mut out: Vec<ReactionSummaryDto> = Vec::new();
    for r in rows {
        let me = viewer == Some(r.user_id);
        match out.iter_mut().find(|s| s.emoji == r.emoji) {
            Some(s) => { s.count += 1; s.me |= me; }
            None => out.push(ReactionSummaryDto { emoji: r.emoji, count: 1, me }),
        }
    }
    out
}

// [ embeds ] ///////////////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize)]
pub struct EmbedDto {
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub site_name: Option<String>,
    pub image_url: Option<String>,
    pub image_width: Option<u32>,
    pub image_height: Option<u32>,
}
impl From<Embed> for EmbedDto {
    fn from(e: Embed) -> Self {
        Self { url: e.url, title: e.title, description: e.description, site_name: e.site_name,
               image_url: e.image_key.as_deref().map(media::media_url),
               image_width: e.image_width, image_height: e.image_height }
    }
}

// [ voice ] ////////////////////////////////////////////////////////////////////////////////////////////

#[derive(Serialize)]
pub struct VoiceTokenDto {
    /// the LiveKit server the client should connect to
    pub url: String,
    pub token: String,
    pub room: Uuid,
}

// [ dms ] //////////////////////////////////////////////////////////////////////////////////////////////

#[derive(Serialize, Clone)]
pub struct DmChannelDto {
    pub id: Uuid,
    pub user: UserGetDto,
    pub last_message_id: Option<Uuid>,
}

#[derive(Deserialize)]
pub struct OpenDmDto {
    pub user_id: Uuid,
}

// [ invites ] //////////////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize)]
pub struct InviteCreateDto {
    pub max_uses: Option<i32>,
    pub max_age_seconds: Option<i64>,
}

#[derive(Deserialize, Serialize)]
pub struct InviteGetDto {
    pub code: String,
    pub server_id: Uuid,
    pub inviter_id: Option<Uuid>,
    pub max_uses: Option<i32>,
    pub uses: i32,
    pub expires_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

impl From<invites::Model> for InviteGetDto {
    fn from(i: invites::Model) -> Self {
        Self {
            code: i.code,
            server_id: i.server_id,
            inviter_id: i.inviter_id,
            max_uses: i.max_uses,
            uses: i.uses,
            expires_at: i.expires_at.map(Into::into),
            created_at: i.created_at.into(),
        }
    }
}

#[derive(Deserialize, Serialize)]
pub struct InvitePreviewDto {
    pub code: String,
    pub server_id: Uuid,
    pub server_name: String,
    pub icon_key: Option<String>,
    pub member_count: i64,
}

// [ roles ] ////////////////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize)]
pub struct RoleGetDto {
    pub id: Uuid,
    pub name: String,
    pub color: Option<i32>,
    pub permissions: String,
    pub position: i32,
    pub created_at: DateTime<Utc>,
}

impl From<roles::Model> for RoleGetDto {
    fn from(r: roles::Model) -> Self {
        Self {
            id: r.id,
            name: r.name,
            color: r.color,
            permissions: r.permissions.to_be_bytes().iter().map(|b| format!("{:02x}", b)).collect(),
            position: r.position,
            created_at: r.created_at.into(),
        }
    }
}

#[derive(Deserialize, Serialize)]
pub struct RoleCreateDto {
    pub name: String,
    pub color: Option<i32>,
    pub permissions: Option<String>,
    pub position: Option<i32>,
}

#[derive(Deserialize, Serialize)]
pub struct RoleUpdateDto {
    pub name: Option<String>,
    pub color: Option<i32>,
    pub permissions: Option<String>,
    pub position: Option<i32>,
}

// [ bots ] /////////////////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize)]
pub struct BotCreateDto {
    pub username: String,
}

// [ read states ] //////////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize)]
pub struct ReadStateGetDto {
    server_id: Option<Uuid>,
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

// [ relationships ] ////////////////////////////////////////////////////////////////////////////////////

#[derive(Serialize)]
pub struct RelationshipGetDto {
    pub user: UserGetDto,
    /// "friend" | "pending_out" | "pending_in" | "blocked"
    pub kind: String,
}

#[derive(Deserialize)]
pub struct FriendRequestDto {
    pub username: String,
}

// [ notifications ] ////////////////////////////////////////////////////////////////////////////////////

#[derive(Serialize, Clone)]
pub struct NotificationSettingDto {
    pub channel_id: Option<Uuid>,
    /// "all" | "mentions" | "none"
    pub level: String,
    pub muted_until: Option<DateTime<Utc>>,
}

impl From<notification_settings::Model> for NotificationSettingDto {
    fn from(m: notification_settings::Model) -> Self {
        Self { channel_id: m.channel_id, level: m.level, muted_until: m.muted_until.map(Into::into) }
    }
}

#[derive(Deserialize)]
pub struct PutSettingDto {
    pub channel_id: Option<Uuid>,
    pub level: String,
    pub muted_until: Option<DateTime<Utc>>,
}
