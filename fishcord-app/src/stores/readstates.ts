import { create } from "zustand";
import { chatApi } from "@/api/chat";
import type { ChannelDto, MessageDto, ReadStateDto } from "@/api/types";

/**
 * Which channels have something new. The server keeps the truth (last message you read + how many times
 * you were mentioned); we mirror it here and keep it current from live events.
 */
interface ReadStatesState {
  selfId: string | null;
  lastRead: Record<string, string | null>;
  mentions: Record<string, number>;
  /** newest message id we know of per channel */
  latest: Record<string, string>;
  setFromReady(selfId: string, rows: ReadStateDto[]): void;
  seedChannels(channels: ChannelDto[], rows: ReadStateDto[] | null): void;
  /** newest message id per conversation, for things not in a server channel list (DMs) */
  seedLatest(pairs: { id: string; last_message_id: string | null }[]): void;
  /** everyMessageCounts: DMs badge on every message from someone else, not just on mentions */
  noteMessage(msg: MessageDto, viewing: boolean, everyMessageCounts?: boolean): void;
  markRead(channelId: string, messageId: string): void;
}

export function mentionsUser(msg: MessageDto, userId: string): boolean {
  return !!msg.mentions?.users?.includes(userId) || !!msg.mentions?.everyone || !!msg.mentions_everyone;
}

const ackTimers = new Map<string, ReturnType<typeof setTimeout>>();

export const useReadStates = create<ReadStatesState>()((set, get) => ({
  selfId: null,
  lastRead: {},
  mentions: {},
  latest: {},

  setFromReady(selfId, rows) {
    const lastRead: Record<string, string | null> = {};
    const mentions: Record<string, number> = {};
    for (const r of rows) {
      lastRead[r.channel_id] = r.last_read_message_id;
      mentions[r.channel_id] = r.mention_count;
    }
    set({ selfId, lastRead, mentions });
  },

  seedChannels(channels, rows) {
    set((s) => {
      const latest = { ...s.latest };
      for (const c of channels) if (c.last_message_id && (!latest[c.id] || c.last_message_id > latest[c.id])) latest[c.id] = c.last_message_id;
      const lastRead = { ...s.lastRead };
      const mentions = { ...s.mentions };
      for (const r of rows ?? []) {
        lastRead[r.channel_id] = r.last_read_message_id;
        mentions[r.channel_id] = r.mention_count;
      }
      return { latest, lastRead, mentions };
    });
  },

  seedLatest(pairs) {
    set((s) => {
      const latest = { ...s.latest };
      for (const p of pairs) if (p.last_message_id && (!latest[p.id] || p.last_message_id > latest[p.id])) latest[p.id] = p.last_message_id;
      return { latest };
    });
  },

  noteMessage(msg, viewing, everyMessageCounts = false) {
    const { selfId } = get();
    set((s) => {
      const latest = { ...s.latest };
      if (!latest[msg.channel_id] || msg.id > latest[msg.channel_id]) latest[msg.channel_id] = msg.id;
      const mentions = { ...s.mentions };
      if (!viewing && selfId && msg.author_id !== selfId && (everyMessageCounts || mentionsUser(msg, selfId))) {
        mentions[msg.channel_id] = (mentions[msg.channel_id] ?? 0) + 1;
      }
      return { latest, mentions };
    });
  },

  markRead(channelId, messageId) {
    const current = get().lastRead[channelId];
    if (current && current >= messageId && !get().mentions[channelId]) return;
    set((s) => ({
      lastRead: { ...s.lastRead, [channelId]: messageId },
      mentions: { ...s.mentions, [channelId]: 0 },
    }));
    // tell the server, but not on every keystroke-speed burst of messages
    clearTimeout(ackTimers.get(channelId));
    ackTimers.set(
      channelId,
      setTimeout(() => {
        ackTimers.delete(channelId);
        chatApi.ack(channelId, messageId).catch(() => {});
      }, 400),
    );
  },
}));

/** Is there anything in this channel you haven't read? */
export function isUnread(s: Pick<ReadStatesState, "lastRead" | "latest">, channelId: string): boolean {
  const latest = s.latest[channelId];
  if (!latest) return false;
  const read = s.lastRead[channelId];
  return !read || latest > read;
}
