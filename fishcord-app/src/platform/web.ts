import type { Platform } from "./types";

// Used when you run `bun run dev` in a normal browser tab. Handy for UI work (devtools, fast reload),
// but it is NOT the real thing: the token sits in localStorage instead of the OS vault.
const PREFIX = "fishcord:";

export function createWebPlatform(): Platform {
  return {
    kind: "web",
    settings: {
      async get<T>(key: string) {
        const raw = localStorage.getItem(PREFIX + "settings:" + key);
        return raw === null ? undefined : (JSON.parse(raw) as T);
      },
      async set<T>(key: string, value: T) {
        localStorage.setItem(PREFIX + "settings:" + key, JSON.stringify(value));
      },
      async delete(key) {
        localStorage.removeItem(PREFIX + "settings:" + key);
      },
    },
    secrets: {
      async get(account) {
        return localStorage.getItem(PREFIX + "secret:" + account);
      },
      async set(account, value) {
        localStorage.setItem(PREFIX + "secret:" + account, value);
      },
      async delete(account) {
        localStorage.removeItem(PREFIX + "secret:" + account);
      },
    },
    async openExternal(url) {
      window.open(url, "_blank", "noopener,noreferrer");
    },
    themeFiles: {
      supported: false,
      async list() {
        return [];
      },
      async openFolder() {},
    },
  };
}
