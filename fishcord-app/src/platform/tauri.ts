import { invoke } from "@tauri-apps/api/core";
import { appDataDir, join } from "@tauri-apps/api/path";
import { BaseDirectory, exists, mkdir, readDir, readTextFile } from "@tauri-apps/plugin-fs";
import { openPath, openUrl } from "@tauri-apps/plugin-opener";
import { load } from "@tauri-apps/plugin-store";
import { parseThemeFile } from "@/themes/parse";
import type { Platform, UserTheme } from "./types";

const THEMES_DIR = "themes";
const baseDir = BaseDirectory.AppData;

async function ensureThemesDir() {
  if (!(await exists(THEMES_DIR, { baseDir }))) {
    await mkdir(THEMES_DIR, { baseDir, recursive: true });
  }
}

export async function createTauriPlatform(): Promise<Platform> {
  // settings.json lives in the app data folder and is written automatically on every change
  const store = await load("settings.json", { defaults: {}, autoSave: true });

  return {
    kind: "tauri",
    settings: {
      async get<T>(key: string) {
        return (await store.get<T>(key)) ?? undefined;
      },
      async set<T>(key: string, value: T) {
        await store.set(key, value);
      },
      async delete(key) {
        await store.delete(key);
      },
    },
    // These call the Rust commands in src-tauri/src/lib.rs (Windows Credential Manager on Windows).
    secrets: {
      async get(account) {
        return (await invoke<string | null>("secret_get", { account })) ?? null;
      },
      async set(account, value) {
        await invoke("secret_set", { account, value });
      },
      async delete(account) {
        await invoke("secret_delete", { account });
      },
    },
    async openExternal(url) {
      await openUrl(url);
    },
    themeFiles: {
      supported: true,
      async list() {
        await ensureThemesDir();
        const entries = await readDir(THEMES_DIR, { baseDir });
        const themes: UserTheme[] = [];
        for (const entry of entries) {
          if (!entry.isFile || !entry.name.toLowerCase().endsWith(".css")) continue;
          const css = await readTextFile(`${THEMES_DIR}/${entry.name}`, { baseDir });
          themes.push(parseThemeFile(entry.name, css));
        }
        return themes.sort((a, b) => a.name.localeCompare(b.name));
      },
      async openFolder() {
        await ensureThemesDir();
        await openPath(await join(await appDataDir(), THEMES_DIR));
      },
    },
  };
}
