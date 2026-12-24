import { create } from "zustand";
import type { Status } from "@/api/types";
import { normalizeBase } from "@/lib/endpoints";
import { getPlatform } from "@/platform";

export type ColorMode = "system" | "light" | "dark";

const DEFAULT_API_BASE = (import.meta.env.VITE_API_BASE as string | undefined) ?? "http://127.0.0.1:8000";

interface SettingsData {
  /** address of your fishcord server, e.g. https://chat.example.com */
  apiBase: string;
  colorMode: ColorMode;
  /** file names of enabled user themes, applied in this order */
  enabledThemes: string[];
  /** the status we announce after connecting */
  presence: Status;
}

interface SettingsState extends SettingsData {
  loaded: boolean;
  load(): Promise<void>;
  update(patch: Partial<SettingsData>): Promise<void>;
}

const defaults: SettingsData = {
  apiBase: DEFAULT_API_BASE,
  colorMode: "system",
  enabledThemes: [],
  presence: "online",
};

export const useSettings = create<SettingsState>()((set, get) => ({
  ...defaults,
  loaded: false,

  async load() {
    if (get().loaded) return;
    const { settings } = await getPlatform();
    const stored: Partial<SettingsData> = {};
    for (const key of Object.keys(defaults) as (keyof SettingsData)[]) {
      const v = await settings.get(key);
      if (v !== undefined) (stored as Record<string, unknown>)[key] = v;
    }
    set({ ...defaults, ...stored, loaded: true });
  },

  async update(patch) {
    if (patch.apiBase !== undefined) {
      const clean = normalizeBase(patch.apiBase);
      if (!clean) throw new Error("That doesn't look like a server address.");
      patch = { ...patch, apiBase: clean };
    }
    set(patch);
    const { settings } = await getPlatform();
    for (const [k, v] of Object.entries(patch)) await settings.set(k, v);
  },
}));
