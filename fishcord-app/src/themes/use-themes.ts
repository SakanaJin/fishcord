import { useEffect } from "react";
import { create } from "zustand";
import { getPlatform, type UserTheme } from "@/platform";
import { useSettings } from "@/stores/settings";
import { applyColorMode, applyUserThemes } from "./manager";

interface ThemeFilesState {
  supported: boolean;
  available: UserTheme[];
  refresh(): Promise<void>;
  openFolder(): Promise<void>;
}

/** The theme files found in the themes folder. */
export const useThemeFiles = create<ThemeFilesState>()((set) => ({
  supported: false,
  available: [],
  async refresh() {
    const { themeFiles } = await getPlatform();
    set({ supported: themeFiles.supported, available: await themeFiles.list() });
  },
  async openFolder() {
    await (await getPlatform()).themeFiles.openFolder();
  },
}));

/** Mount once near the root: keeps <html> and <head> in sync with the settings. */
export function useThemeEffects() {
  const loaded = useSettings((s) => s.loaded);
  const colorMode = useSettings((s) => s.colorMode);
  const enabled = useSettings((s) => s.enabledThemes);
  const available = useThemeFiles((s) => s.available);

  useEffect(() => {
    if (loaded) void useThemeFiles.getState().refresh();
  }, [loaded]);

  useEffect(() => {
    applyColorMode(colorMode);
    if (colorMode !== "system") return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = () => applyColorMode("system");
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [colorMode]);

  useEffect(() => {
    applyUserThemes(available, enabled);
  }, [available, enabled]);
}
