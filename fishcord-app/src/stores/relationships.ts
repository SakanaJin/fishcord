import { create } from "zustand";
import { ApiError } from "@/api/client";
import { socialApi } from "@/api/social";
import type { RelationshipDto, RelationshipKind } from "@/api/types";

interface RelationshipsState {
  items: RelationshipDto[];
  load(): Promise<void>;
  /** live events */
  upsert(rel: RelationshipDto): void;
  removeUser(userId: string): void;
  /** These talk to the server and THROW if it says no, so the caller can show why. */
  sendRequest(username: string): Promise<RelationshipDto>;
  accept(userId: string): Promise<void>;
  remove(userId: string): Promise<void>;
  block(userId: string): Promise<void>;
}

export const useRelationships = create<RelationshipsState>()((set, get) => ({
  items: [],

  async load() {
    try {
      set({ items: await socialApi.relationships() });
    } catch {
      /* the next reconnect will try again */
    }
  },

  upsert: (rel) =>
    set((s) => ({ items: s.items.some((r) => r.user.id === rel.user.id) ? s.items.map((r) => (r.user.id === rel.user.id ? rel : r)) : [...s.items, rel] })),

  removeUser: (userId) => set((s) => ({ items: s.items.filter((r) => r.user.id !== userId) })),

  async sendRequest(username) {
    try {
      const rel = await socialApi.sendRequest(username);
      get().upsert(rel);
      return rel;
    } catch (e) {
      // the server answers "not found" for an unknown username; say it in words
      if (e instanceof ApiError && e.status === 404) throw new Error("No user with that username.");
      throw e;
    }
  },

  async accept(userId) {
    await socialApi.accept(userId);
    const rel = get().items.find((r) => r.user.id === userId);
    if (rel) get().upsert({ ...rel, kind: "friend" }); // the RELATIONSHIP_UPDATE event says the same; doing it twice is harmless
  },

  async remove(userId) {
    await socialApi.remove(userId);
    get().removeUser(userId);
  },

  async block(userId) {
    get().upsert(await socialApi.block(userId));
  },
}));

export const ofKind = (items: RelationshipDto[], kind: RelationshipKind) => items.filter((r) => r.kind === kind);
