import type { DmChannelDto, ReactionEvent, ReadyPayload, RelationshipDto } from "@/api/types";

/**
 * Every event the backend can push, with the payload types we've written down so far.
 * Anything typed `unknown` is sent by the backend but has no frontend type yet: add the
 * interface in api/types.ts when you build the feature that needs it.
 */
export interface GatewayEventMap {
  READY: ReadyPayload; // not a backend dispatch name: the client emits it for the "ready" frame
  PRESENCE_UPDATE: { user_id: string; status: "online" | "idle" | "dnd" | "offline" };

  MESSAGE_CREATE: unknown;
  MESSAGE_UPDATE: unknown;
  MESSAGE_DELETE: unknown;
  TYPING_START: unknown;
  REACTION_ADD: ReactionEvent;
  REACTION_REMOVE: ReactionEvent;

  CHANNEL_CREATE: unknown;
  CHANNEL_UPDATE: unknown;
  CHANNEL_DELETE: unknown;
  CHANNEL_PERMISSIONS_UPDATE: unknown; // refetch the server

  ROLE_CREATE: unknown;
  ROLE_UPDATE: unknown;
  ROLE_DELETE: unknown;
  MEMBER_ADD: unknown;
  MEMBER_UPDATE: unknown;
  MEMBER_REMOVE: unknown;
  SERVER_UPDATE: unknown;
  SERVER_DELETE: unknown;
  SERVER_REMOVE: unknown;
  USER_UPDATE: unknown;
  EMOJI_CREATE: unknown;
  EMOJI_UPDATE: unknown;
  EMOJI_DELETE: unknown;

  DM_CHANNEL_CREATE: DmChannelDto;
  RELATIONSHIP_ADD: RelationshipDto;
  RELATIONSHIP_UPDATE: RelationshipDto;
  RELATIONSHIP_REMOVE: { user_id: string };
  NOTIFICATION_SETTINGS_UPDATE: unknown;
  NOTIFICATION_SETTINGS_DELETE: unknown;
  VOICE_STATE_UPDATE: unknown;
}

export type GatewayEventName = keyof GatewayEventMap;
