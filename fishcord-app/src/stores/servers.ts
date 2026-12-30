import { create } from "zustand";
import { chatApi } from "@/api/chat";
import { ApiError } from "@/api/client";
import type { MemberDto, ServerDetailDto, ServerSummary } from "@/api/types";
import { useReadStates } from "./readstates";

interface ServersState {
  /** the sidebar list: every server you're in */
  list: ServerSummary[];
  /** full info (channels, roles, your permissions), fetched when you open a server */
  details: Record<string, ServerDetailDto>;
  members: Record<string, MemberDto[]>;
  loadError: Record<string, string>;
  setList(list: ServerSummary[]): void;
  addToList(s: ServerSummary): void;
  removeServer(id: string): void;
  loadServer(id: string, force?: boolean): Promise<boolean>;
}

export const useServers = create<ServersState>()((set, get) => ({
  list: [],
  details: {},
  members: {},
  loadError: {},

  setList: (list) => set({ list }),

  addToList: (s) =>
    set((state) => ({ list: state.list.some((x) => x.id === s.id) ? state.list.map((x) => (x.id === s.id ? { ...x, ...s } : x)) : [...state.list, s] })),

  removeServer: (id) =>
    set((s) => {
      const { [id]: _d, ...details } = s.details;
      const { [id]: _m, ...members } = s.members;
      return { list: s.list.filter((x) => x.id !== id), details, members };
    }),

  /** Fetch a server's details and members. Returns false if it couldn't be loaded. */
  async loadServer(id, force = false) {
    if (!force && get().details[id] && get().members[id]) return true;
    try {
      const [detail, members] = await Promise.all([chatApi.getServer(id), chatApi.getMembers(id)]);
      useReadStates.getState().seedChannels(detail.channels, detail.read_states);
      set((s) => ({
        details: { ...s.details, [id]: detail },
        members: { ...s.members, [id]: members },
        loadError: { ...s.loadError, [id]: "" },
      }));
      return true;
    } catch (e) {
      if (e instanceof ApiError && (e.status === 403 || e.status === 404)) {
        get().removeServer(id); // we were removed, or it was deleted
      } else {
        set((s) => ({ loadError: { ...s.loadError, [id]: e instanceof Error ? e.message : "Couldn't load this server." } }));
      }
      return false;
    }
  },
}));
