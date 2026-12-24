import { createWebPlatform } from "./web";
import type { Platform } from "./types";

export type { Platform, UserTheme } from "./types";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

let cached: Promise<Platform> | null = null;

/** The one place that decides which platform we are on. */
export function getPlatform(): Promise<Platform> {
  cached ??= isTauri
    ? import("./tauri").then((m) => m.createTauriPlatform())
    : Promise.resolve(createWebPlatform());
  return cached;
}
