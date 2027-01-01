/**
 * @mention helpers for the composer. The user sees and types readable text ("hi @Tuna"); the server
 * wants ID tokens ("hi <@3f2a...>"). We remember which readable label each picked person maps to
 * and swap them just before sending.
 */
export interface Mentionable {
  kind: "user" | "role" | "everyone";
  id: string;
  label: string;
  sublabel?: string;
  avatarKey?: string | null;
}

export function mentionToken(m: Mentionable): string {
  return m.kind === "user" ? `<@${m.id}>` : m.kind === "role" ? `<@&${m.id}>` : "@everyone";
}

/** If the caret sits inside an @word, say where its "@" is and what has been typed after it. */
export function findMentionQuery(text: string, caret: number): { start: number; query: string } | null {
  const before = text.slice(0, caret);
  const m = /(^|\s)@([^\s@]*)$/.exec(before);
  if (!m) return null;
  return { start: before.length - m[2].length - 1, query: m[2] };
}

/** Best matches first: names that start with the query, then names that contain it. */
export function filterMentionables(list: Mentionable[], query: string, limit = 8): Mentionable[] {
  const q = query.toLowerCase();
  const rank = (m: Mentionable) => {
    if (!q) return 0;
    const l = m.label.toLowerCase();
    const s = (m.sublabel ?? "").toLowerCase();
    if (l.startsWith(q) || s.startsWith(q)) return 0;
    if (l.includes(q) || s.includes(q)) return 1;
    return -1;
  };
  return list
    .map((m) => ({ m, r: rank(m) }))
    .filter((x) => x.r >= 0)
    .sort((a, b) => a.r - b.r || a.m.label.localeCompare(b.m.label))
    .slice(0, limit)
    .map((x) => x.m);
}

const escapeRegExp = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const WORD = "\\p{L}\\p{N}_";

/**
 * Replace each picked "@Label" with its token. One pass over the text (not one per label), so a token we
 * just inserted can never be mistaken for the start of another label.
 */
export function applyMentions(text: string, map: Map<string, string>): string {
  if (map.size === 0) return text;
  const labels = [...map.keys()].sort((a, b) => b.length - a.length); // longest first: "@Tuna2" before "@Tuna"
  const re = new RegExp(`(^|[^${WORD}])(${labels.map(escapeRegExp).join("|")})(?![${WORD}])`, "gu");
  return text.replace(re, (_whole, before: string, label: string) => before + (map.get(label) ?? label));
}

/** The reverse, for editing: show "@Tuna" instead of "<@id>", and remember how to turn it back. */
export function tokensToLabels(
  content: string,
  resolve: (kind: "user" | "role", id: string) => string | undefined,
): { text: string; map: Map<string, string> } {
  const map = new Map<string, string>();
  const text = content.replace(/<@(&?)([0-9a-fA-F-]{36})>/g, (whole, amp: string, id: string) => {
    const name = resolve(amp ? "role" : "user", id);
    if (!name) return whole; // someone who left: leave the raw token
    const label = `@${name}`;
    const existing = map.get(label);
    if (existing && existing !== whole) return whole; // two people with the same name: keep the raw token
    map.set(label, whole);
    return label;
  });
  return { text, map };
}
