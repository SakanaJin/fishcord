import { getPlatform } from "@/platform";

/** Links open in the real browser, never inside the app window. */
export async function openExternal(url: string) {
  try {
    await (await getPlatform()).openExternal(url);
  } catch (e) {
    console.error("couldn't open link", e);
  }
}
