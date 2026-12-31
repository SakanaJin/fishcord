import { create } from "zustand";
import { chatApi } from "@/api/chat";
import type { AttachmentDto, MessageDto, ReactionEvent } from "@/api/types";
import { applyReaction, mergeNewest, messageKey, prependOlder, upsert, type LocalMessage } from "@/lib/messages";

const PAGE = 50;

interface ChannelMessages {
  /** oldest first */
  items: LocalMessage[];
  hasMore: boolean;
  loading: boolean;
  loaded: boolean;
  error: string | null;
}

interface MessagesState {
  channels: Record<string, ChannelMessages>;
  open(channelId: string): Promise<void>;
  reload(channelId: string): Promise<void>;
  loadOlder(channelId: string): Promise<void>;
  send(channelId: string, content: string, nonce: string, authorId: string, attachments?: AttachmentDto[]): Promise<void>;
  retry(channelId: string, nonce: string): Promise<void>;
  discard(channelId: string, nonce: string): void;
  /** These three talk to the server and THROW if it says no, so the caller can show why. */
  edit(channelId: string, messageId: string, content: string): Promise<void>;
  deleteMessage(channelId: string, messageId: string): Promise<void>;
  react(channelId: string, messageId: string, emoji: string, add: boolean): Promise<void>;
  /** live events */
  receive(msg: MessageDto): void;
  remove(channelId: string, messageId: string): void;
  applyReaction(ev: ReactionEvent, add: boolean, selfId: string | null): void;
}

const empty = (): ChannelMessages => ({ items: [], hasMore: false, loading: false, loaded: false, error: null });

export const useMessages = create<MessagesState>()((set, get) => {
  const patch = (channelId: string, fn: (c: ChannelMessages) => Partial<ChannelMessages>) =>
    set((s) => {
      const cur = s.channels[channelId] ?? empty();
      return { channels: { ...s.channels, [channelId]: { ...cur, ...fn(cur) } } };
    });

  // page.items arrive newest-first; the UI wants oldest-first. Anything that isn't from this channel is dropped.
  const oldestFirst = (items: MessageDto[], channelId: string) => items.filter((m) => m.channel_id === channelId).reverse();

  return {
    channels: {},

    /** Called when you open a channel: loads the newest page the first time, does nothing after that. */
    async open(channelId) {
      const cur = get().channels[channelId];
      if (cur?.loaded || cur?.loading) return;
      patch(channelId, () => ({ loading: true, error: null }));
      try {
        const page = await chatApi.getMessages(channelId, undefined, PAGE);
        patch(channelId, (c) => ({
          items: mergeNewest(c.items, oldestFirst(page.items, channelId)),
          hasMore: page.pagination.has_more,
          loading: false,
          loaded: true,
        }));
      } catch (e) {
        patch(channelId, () => ({ loading: false, error: e instanceof Error ? e.message : "Couldn't load messages." }));
      }
    },

    /** After a reconnect: catch up on anything we missed. */
    async reload(channelId) {
      if (!get().channels[channelId]?.loaded) return;
      try {
        const page = await chatApi.getMessages(channelId, undefined, PAGE);
        patch(channelId, (c) => ({ items: mergeNewest(c.items, oldestFirst(page.items, channelId)) }));
      } catch {
        /* the next reconnect will try again */
      }
    },

    async loadOlder(channelId) {
      const cur = get().channels[channelId];
      if (!cur || cur.loading || !cur.hasMore) return;
      const oldest = cur.items.find((m) => !m.pending && !m.failed);
      if (!oldest) return;
      patch(channelId, () => ({ loading: true }));
      try {
        const page = await chatApi.getMessages(channelId, oldest.id, PAGE);
        patch(channelId, (c) => ({
          items: prependOlder(c.items, oldestFirst(page.items, channelId)),
          hasMore: page.pagination.has_more,
          loading: false,
        }));
      } catch {
        patch(channelId, () => ({ loading: false }));
      }
    },

    /** Show the message right away (greyed out), send it, and swap in the server's copy when it confirms. */
    async send(channelId, content, nonce, authorId, attachments = []) {
      const local: LocalMessage = {
        id: nonce,
        snowflake_id: nonce,
        channel_id: channelId,
        author_id: authorId,
        content,
        reply_to_id: null,
        pinned: false,
        edited_at: null,
        created_at: new Date().toISOString(),
        attachments,
        reactions: [],
        pending: true,
      };
      patch(channelId, (c) => ({ items: upsert(c.items, local) }));
      try {
        const saved = await chatApi.sendMessage(channelId, {
          snowflake_id: nonce,
          content,
          ...(attachments.length ? { attachment_ids: attachments.map((a) => a.id) } : {}),
        });
        // the live event may have beaten this response; upsert matches on the shared id either way
        patch(channelId, (c) => ({ items: upsert(c.items, { ...saved, snowflake_id: saved.snowflake_id ?? nonce }) }));
      } catch {
        patch(channelId, (c) => ({ items: c.items.map((m) => (messageKey(m) === nonce ? { ...m, pending: false, failed: true } : m)) }));
      }
    },

    async retry(channelId, nonce) {
      const m = get().channels[channelId]?.items.find((x) => messageKey(x) === nonce);
      if (!m) return;
      get().discard(channelId, nonce);
      await get().send(channelId, m.content, nonce, m.author_id ?? "", m.attachments);
    },

    discard(channelId, nonce) {
      patch(channelId, (c) => ({ items: c.items.filter((m) => messageKey(m) !== nonce) }));
    },

    async edit(channelId, messageId, content) {
      const saved = await chatApi.editMessage(channelId, messageId, content);
      patch(channelId, (c) => ({ items: upsert(c.items, saved) }));
    },

    async deleteMessage(channelId, messageId) {
      await chatApi.deleteMessage(channelId, messageId);
      get().remove(channelId, messageId); // the MESSAGE_DELETE event does the same; removing twice is harmless
    },

    /** No optimistic update: the server's REACTION_ADD / REACTION_REMOVE event (sent to us too) updates the chip. */
    async react(channelId, messageId, emoji, add) {
      if (add) await chatApi.addReaction(channelId, messageId, emoji);
      else await chatApi.removeReaction(channelId, messageId, emoji);
    },

    /** A live MESSAGE_CREATE / MESSAGE_UPDATE. Channels we haven't opened yet don't need it: they load fresh. */
    receive(msg) {
      if (!get().channels[msg.channel_id]?.loaded) return;
      patch(msg.channel_id, (c) => ({ items: upsert(c.items, msg) }));
    },

    remove(channelId, messageId) {
      if (!get().channels[channelId]?.loaded) return;
      patch(channelId, (c) => ({ items: c.items.filter((m) => m.id !== messageId) }));
    },

    applyReaction(ev, add, selfId) {
      if (!get().channels[ev.channel_id]?.loaded) return;
      patch(ev.channel_id, (c) => ({
        items: c.items.map((m) =>
          m.id === ev.message_id ? { ...m, reactions: applyReaction(m.reactions, ev.emoji, add, ev.user_id === selfId) } : m,
        ),
      }));
    },
  };
});
