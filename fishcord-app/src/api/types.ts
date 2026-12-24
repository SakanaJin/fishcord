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

export interface ServerInfoDto {
  id: string;
  owner_id: string;
  name: string;
  icon_key: string | null;
  created_at: string;
}

export interface DmChannelDto {
  id: string;
  user: UserDto;
  last_message_id: string | null;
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
