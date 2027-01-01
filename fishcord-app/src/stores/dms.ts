import { create } from "zustand";
import { socialApi } from "@/api/social";
import type { DmChannelDto } from "@/api/types";
import { useNav } from "./nav";

/** A conversation with nothing in it yet counts as the newest, so one you just opened stays on top. */
const recency = (d: DmChannelDto) => d.last_message_id ?? "\uffff";
const byRecent = (a: DmChannelDto, b: DmChannelDto) => (recency(a) < recency(b) ? 1 : recency(a) > recency(b) ? -1 : 0);

interface DmsState {
  /** your conversations, most recent first */
  list: DmChannelDto[];
  setList(list: DmChannelDto[]): void;
  upsert(dm: DmChannelDto): void;
  /** a message arrived in this conversation: move it to the top */
  touch(channelId: string, messageId: string): void;
}

export const useDms = create<DmsState>()((set) => ({
  list: [],
  setList: (list) => set({ list: list.slice().sort(byRecent) }),
  upsert: (dm) =>
    set((s) => ({ list: (s.list.some((d) => d.id === dm.id) ? s.list.map((d) => (d.id === dm.id ? { ...d, ...dm } : d)) : [...s.list, dm]).sort(byRecent) })),
  touch: (channelId, messageId) =>
    set((s) => ({
      list: s.list
        .map((d) => (d.id === channelId && (!d.last_message_id || messageId > d.last_message_id) ? { ...d, last_message_id: messageId } : d))
        .sort(byRecent),
    })),
}));

/** Open (or create) the conversation with someone and switch to it. Throws if the server says no. */
export async function openDirectMessage(userId: string): Promise<void> {
  const dm = await socialApi.openDm(userId);
  useDms.getState().upsert(dm);
  useNav.getState().selectDm(dm.id);
}
