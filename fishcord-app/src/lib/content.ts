/**
 * Message text is stored raw, with ID tokens for mentions: `<@user_id>`, `<@&role_id>`, `@everyone`.
 * This turns a string into pieces the UI can render (names for mentions, clickable links).
 * Markdown comes later and will slot in as another piece type.
 */
export type Piece =
  | { type: "text"; value: string }
  | { type: "user"; id: string }
  | { type: "role"; id: string }
  | { type: "everyone" }
  | { type: "link"; url: string };

const TOKEN = /(<@&?[0-9a-fA-F-]{36}>|@everyone|https?:\/\/[^\s<>]+)/g;
const TRAILING = /[.,!?;:)\]*_]+$/;

export function tokenize(content: string): Piece[] {
  const out: Piece[] = [];
  for (const part of content.split(TOKEN)) {
    if (!part) continue;
    const mention = part.match(/^<@(&?)([0-9a-fA-F-]{36})>$/);
    if (mention) {
      out.push(mention[1] ? { type: "role", id: mention[2] } : { type: "user", id: mention[2] });
    } else if (part === "@everyone") {
      out.push({ type: "everyone" });
    } else if (/^https?:\/\//.test(part)) {
      // punctuation right after a link usually belongs to the sentence, not the url
      const trail = part.match(TRAILING)?.[0] ?? "";
      const url = trail ? part.slice(0, -trail.length) : part;
      out.push({ type: "link", url });
      if (trail) out.push({ type: "text", value: trail });
    } else {
      out.push({ type: "text", value: part });
    }
  }
  return out;
}
