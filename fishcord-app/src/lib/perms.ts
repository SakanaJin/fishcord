// Permission bits, mirroring fishcord-backend/src/utils/perms.rs. BigInt because the backend uses
// 63-bit numbers (it sends them as strings for the same reason). BigInt(...) calls instead of the
// 1n literal syntax so older webviews can still build the app.
const bit = (n: number) => BigInt(1) << BigInt(n);

export const Perm = {
  VIEW_CHANNEL: bit(0),
  SEND_MESSAGES: bit(1),
  MANAGE_MESSAGES: bit(2),
  MENTION_EVERYONE: bit(3),
  CONNECT_VOICE: bit(4),
  MANAGE_ROLES: bit(5),
  MANAGE_CHANNELS: bit(6),
  MANAGE_SERVER: bit(7),
  CREATE_INVITE: bit(8),
  KICK_MEMBERS: bit(9),
  BAN_MEMBERS: bit(10),
  READ_MESSAGE_HISTORY: bit(11),
  ATTACH_FILES: bit(12),
  ADD_REACTIONS: bit(13),
  MANAGE_EMOJIS: bit(14),
  ADMINISTRATOR: bit(62),
} as const;

export function parsePerms(s: string | null | undefined): bigint {
  try {
    return BigInt(s ?? "0");
  } catch {
    return BigInt(0);
  }
}

/** True if `bits` includes `flag`. Administrators can do everything. */
export function hasPerm(bits: bigint, flag: bigint): boolean {
  return (bits & Perm.ADMINISTRATOR) !== BigInt(0) || (bits & flag) === flag;
}
