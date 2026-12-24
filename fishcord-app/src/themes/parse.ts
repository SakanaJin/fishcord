import type { UserTheme } from "@/platform/types";

/**
 * A theme file may start with a comment that describes it:
 *
 *   /*
 *    * @name Nier Automata
 *    * @author someone
 *    * @description Beige and brown.
 *    *​/
 */
export function parseThemeFile(fileName: string, css: string): UserTheme {
  const header = css.match(/^\s*\/\*([\s\S]*?)\*\//)?.[1] ?? "";
  const field = (key: string) =>
    header.match(new RegExp(`@${key}[ \\t]+(.+)`))?.[1]?.replace(/[*\s]+$/, "").trim() || undefined;
  return {
    id: fileName,
    name: field("name") ?? fileName.replace(/\.css$/i, ""),
    author: field("author"),
    description: field("description"),
    css,
  };
}
