import type { UserTheme } from "@/platform";
import type { ColorMode } from "@/stores/settings";

const STYLE_ATTR = "data-fc-user-theme";

/** "system" follows the OS; otherwise the user's pick. Sets <html data-theme="light|dark">. */
export function applyColorMode(mode: ColorMode): "light" | "dark" {
  const resolved =
    mode === "system" ? (window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light") : mode;
  document.documentElement.dataset.theme = resolved;
  document.documentElement.style.colorScheme = resolved;
  return resolved;
}

/**
 * Inject the enabled user themes as <style> tags at the END of <head>, in the order the user enabled
 * them, so they win over the app's own CSS when specificity ties. Replaces whatever was there.
 */
export function applyUserThemes(available: UserTheme[], enabled: string[]) {
  document.head.querySelectorAll(`style[${STYLE_ATTR}]`).forEach((el) => el.remove());
  for (const id of enabled) {
    const theme = available.find((t) => t.id === id);
    if (!theme) continue; // file was deleted
    const el = document.createElement("style");
    el.setAttribute(STYLE_ATTR, id);
    el.textContent = theme.css;
    document.head.appendChild(el);
  }
}
