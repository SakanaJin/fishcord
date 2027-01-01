// Shapes the backend sends. Mirrors the DTOs in fishcord-backend/src/controllers/v1/dtos.rs.

export type Status = "online" | "idle" | "dnd" | "invisible";

export interface UserDto {
  id: string;
  username: string;
  display_name: string | null;
  avatar_key: string | null;
  is_bot: boolean;
  created_at: string;
}

export interface LoginResponse {
  token: string;
  user: UserDto;
}

export interface RegisterBody {
  username: string;
  display_name?: string;
  email: string;
  /** the registration token you generated with the fishy CLI */
  token: string;
  password: string;
}

export interface ServerInfoDto extends ServerSummary {
  owner_id: string;
  created_at: string;
}

export interface DmChannelDto {
  id: string;
  user: UserDto;
  last_message_id: string | null;
}

/** "friend" | "pending_out" (I asked them) | "pending_in" (they asked me) | "blocked" (I blocked them) */
export type RelationshipKind = "friend" | "pending_out" | "pending_in" | "blocked";

export interface RelationshipDto {
  user: UserDto;
  kind: RelationshipKind;
}

export interface ReadStateDto {
  channel_id: string;
  last_read_message_id: string | null;
  mention_count: number;
}

export interface PresenceDto {
  user_id: string;
  status: "online" | "idle" | "dnd";
}

/** `d` of the gateway "ready" frame */
export interface ReadyPayload {
  user: UserDto;
  servers: ServerInfoDto[];
  dm_channels: DmChannelDto[];
  read_states: ReadStateDto[];
  presences: PresenceDto[];
}

// ---- servers, channels, members --------------------------------------------------------------

export interface RoleDto {
  id: string;
  name: string;
  /** 0xRRGGBB, or null for no color */
  color: number | null;
  position: number;
}

export interface ChannelDto {
  id: string;
  name: string;
  kind: "text" | "voice" | "category" | "dm";
  topic: string | null;
  position: number;
  /** the category this channel sits under. The backend must send it (see the dtos.rs note); until then undefined. */
  parent_id?: string | null;
  last_message_id: string | null;
}

/** GET /servers/:id: the server with its roles and the channels *you* are allowed to see. */
export interface ServerDetailDto {
  id: string;
  name: string;
  icon_key: string | null;
  created_at: string;
  roles: RoleDto[];
  channels: ChannelDto[];
  read_states: ReadStateDto[] | null;
  /** your server-level permission bits, as a decimal string */
  permissions: string;
}

/** What the server list needs: ready.servers, created servers and redeemed invites all have at least this. */
export interface ServerSummary {
  id: string;
  name: string;
  icon_key: string | null;
}

export interface MemberDto {
  id: string;
  username: string;
  display_name: string | null;
  nickname: string | null;
  avatar_key: string | null;
  is_bot: boolean;
  joined_at: string;
  role_ids: string[];
}

export interface InviteDto {
  code: string;
}

// ---- messages --------------------------------------------------------------------------------

export interface AttachmentDto {
  id: string;
  filename: string;
  content_type: string;
  size_bytes: number;
  width: number | null;
  height: number | null;
  url: string;
  thumbnail_url: string | null;
}

export interface EmbedDto {
  url: string;
  title: string | null;
  description: string | null;
  site_name: string | null;
  image_url: string | null;
  image_width: number | null;
  image_height: number | null;
}

export interface ReactionDto {
  emoji: string;
  count: number;
  /** did I react with this one. Only trustworthy in history fetches; live events can't know who is looking. */
  me: boolean;
}

/** payload of the REACTION_ADD / REACTION_REMOVE gateway events */
export interface ReactionEvent {
  channel_id: string;
  message_id: string;
  user_id: string;
  emoji: string;
}

export interface MessageDto {
  id: string;
  /** the id the sender chose for this message; lets the sender's client match its pending copy */
  snowflake_id?: string | null;
  channel_id: string;
  author_id: string | null;
  content: string;
  reply_to_id: string | null;
  pinned: boolean;
  mentions_everyone?: boolean;
  edited_at: string | null;
  created_at: string;
  attachments: AttachmentDto[];
  reactions?: ReactionDto[];
  mentions?: { users: string[]; roles: string[]; everyone?: boolean | null };
  embeds?: EmbedDto[];
}

export interface MessagePage {
  items: MessageDto[]; // newest first
  pagination: { page_size: number; has_more: boolean };
}
