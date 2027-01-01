import { create } from "zustand";
import type { ServerDetailDto } from "@/api/types";
import { useServers } from "./servers";

/** What you're looking at: which server, which channel, and whether the member list is open. */
interface NavState {
  selectedServerId: string | null;
  selectedChannelId: string | null;
  /** on Home: the open conversation, or null for the Friends view (a DM is also a channel, so selectedChannelId holds the same id) */
  selectedDmId: string | null;
  /** the last channel you had open in each server, so switching back lands you where you were */
  lastChannel: Record<string, string>;
  showMembers: boolean;
  selectServer(id: string | null): Promise<void>;
  /** go Home and open a conversation (or the Friends view when null) */
  selectDm(id: string | null): void;
  selectChannel(id: string): void;
  toggleMembers(): void;
  /** call after server data changed: if the open channel vanished, pick another */
  reconcile(): void;
  serverGone(id: string): void;
}

export function defaultChannelId(detail: ServerDetailDto, remembered?: string): string | null {
  const text = detail.channels.filter((c) => c.kind === "text").sort((a, b) => a.position - b.position);
  if (remembered && text.some((c) => c.id === remembered)) return remembered;
  return text[0]?.id ?? null;
}

export const useNav = create<NavState>()((set, get) => ({
  selectedServerId: null,
  selectedChannelId: null,
  selectedDmId: null,
  lastChannel: {},
  showMembers: true,

  async selectServer(id) {
    if (id === null) return set({ selectedServerId: null, selectedChannelId: null, selectedDmId: null });
    set({ selectedServerId: id, selectedChannelId: null, selectedDmId: null });
    const ok = await useServers.getState().loadServer(id);
    if (!ok || get().selectedServerId !== id) return; // failed, or you already clicked somewhere else
    get().reconcile();
  },

  selectDm(id) {
    set({ selectedServerId: null, selectedDmId: id, selectedChannelId: id });
  },

  selectChannel(id) {
    const serverId = get().selectedServerId;
    set((s) => ({ selectedChannelId: id, lastChannel: serverId ? { ...s.lastChannel, [serverId]: id } : s.lastChannel }));
  },

  toggleMembers: () => set((s) => ({ showMembers: !s.showMembers })),

  reconcile() {
    const { selectedServerId, selectedChannelId, lastChannel } = get();
    if (!selectedServerId) return;
    const detail = useServers.getState().details[selectedServerId];
    if (!detail) {
      // the server vanished from our cache (we were removed)
      if (!useServers.getState().list.some((s) => s.id === selectedServerId)) set({ selectedServerId: null, selectedChannelId: null });
      return;
    }
    const stillThere = selectedChannelId && detail.channels.some((c) => c.id === selectedChannelId && c.kind === "text");
    if (!stillThere) set({ selectedChannelId: defaultChannelId(detail, lastChannel[selectedServerId]) });
  },

  serverGone(id) {
    if (get().selectedServerId === id) set({ selectedServerId: null, selectedChannelId: null });
  },
}));
