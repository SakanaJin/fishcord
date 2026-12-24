/** Turn whatever the user typed into a clean server address, or null if it isn't one. */
export function normalizeBase(input: string): string | null {
  let s = input.trim();
  if (!s) return null;
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(s)) {
    // no scheme: plain http for machines on your own network, https for everything else
    const local = /^(localhost|127\.|10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)/i.test(s);
    s = (local ? "http://" : "https://") + s;
  }
  try {
    const url = new URL(s);
    if (url.protocol !== "http:" && url.protocol !== "https:") return null;
    return url.origin + url.pathname.replace(/\/+$/, "");
  } catch {
    return null;
  }
}

export const apiUrl = (base: string) => `${base}/api/v1`;

export function gatewayUrl(base: string): string {
  const url = new URL(base);
  url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
  return url.toString().replace(/\/+$/, "") + "/api/v1/gateway";
}

/** Public path (the backend returns media as `/media/<key>`). */
export const mediaUrl = (base: string, keyOrPath: string) =>
  keyOrPath.startsWith("/media/") ? base + keyOrPath : `${base}/media/${keyOrPath}`;
