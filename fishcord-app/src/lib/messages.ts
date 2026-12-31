import type { MessageDto, ReactionDto } from "@/api/types";
import { formatDay } from "./format";

/** A message as the UI holds it: the server's version, plus local-only flags for messages we're still sending. */
export interface LocalMessage extends MessageDto {
  pending?: boolean;
  failed?: boolean;
}

/** The same message keeps one key from "pending" to "confirmed": the id the sender picked. */
export const messageKey = (m: MessageDto) => m.snowflake_id ?? m.id;

/**
 * Confirmed messages sort by id (UUIDv7, so string order is time order). Messages we haven't had confirmed,
 * still sending or failed, go last in the order they were written. They can't be sorted by id: that is
 * a random id we made up ourselves, which has no time order relative to the server's ids.
 */
function byTime(a: LocalMessage, b: LocalMessage): number {
  const aLocal = !!(a.pending || a.failed);
  const bLocal = !!(b.pending || b.failed);
  if (aLocal !== bLocal) return aLocal ? 1 : -1;
  if (aLocal) return a.created_at < b.created_at ? -1 : a.created_at > b.created_at ? 1 : 0;
  return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
}

/**
 * Update events (an edit, a pin, a link preview arriving) are built on the server without knowing who is
 * looking, so every reaction in them says me=false. Keep what we already knew about which ones are mine,
 * and keep the React key (snowflake_id) stable so the row isn't torn down and rebuilt.
 */
export function mergeUpdate(old: LocalMessage | undefined, msg: LocalMessage): LocalMessage {
  if (!old) return msg;
  const mine = new Set((old.reactions ?? []).filter((r) => r.me).map((r) => r.emoji));
  return {
    ...msg,
    snowflake_id: msg.snowflake_id ?? old.snowflake_id,
    reactions: (msg.reactions ?? []).map((r) => ({ ...r, me: r.me || mine.has(r.emoji) })),
  };
}

/** Apply one REACTION_ADD / REACTION_REMOVE to a message's reaction list. `mine` = the event is about me. */
export function applyReaction(reactions: ReactionDto[] | undefined, emoji: string, add: boolean, mine: boolean): ReactionDto[] {
  const list = (reactions ?? []).map((r) => ({ ...r }));
  const i = list.findIndex((r) => r.emoji === emoji);
  if (add) {
    if (i >= 0) {
      list[i].count++;
      if (mine) list[i].me = true;
    } else {
      list.push({ emoji, count: 1, me: mine });
    }
  } else if (i >= 0) {
    list[i].count--;
    if (mine) list[i].me = false;
    if (list[i].count <= 0) list.splice(i, 1);
  }
  return list;
}

/** Insert or replace one message (a live event, or the server confirming a pending one). */
export function upsert(items: LocalMessage[], msg: LocalMessage): LocalMessage[] {
  const key = messageKey(msg);
  const i = items.findIndex((m) => messageKey(m) === key || m.id === msg.id);
  if (i >= 0) {
    const next = items.slice();
    next[i] = mergeUpdate(items[i], msg);
    return next.sort(byTime);
  }
  return [...items, msg].sort(byTime);
}

/** Older messages from paging backwards (`older` is oldest-first). Skips ones we already have. */
export function prependOlder(items: LocalMessage[], older: MessageDto[]): LocalMessage[] {
  const have = new Set(items.map((m) => m.id));
  return [...older.filter((m) => !have.has(m.id)), ...items].sort(byTime);
}

/**
 * Reconcile after (re)connecting: `fetched` is the server's newest page (oldest-first). Everything in
 * that range is replaced by what the server says (so messages deleted while we were offline vanish),
 * older history we already hold is kept, and messages we're still sending stay.
 */
export function mergeNewest(existing: LocalMessage[], fetched: MessageDto[]): LocalMessage[] {
  const pending = existing.filter((m) => m.pending || m.failed);
  const confirmed = existing.filter((m) => !m.pending && !m.failed);
  const oldestFetched = fetched[0]?.id;
  const keep = oldestFetched ? confirmed.filter((m) => m.id < oldestFetched) : [];
  const stillPending = pending.filter((p) => !fetched.some((f) => messageKey(f) === messageKey(p)));
  return [...keep, ...fetched, ...stillPending].sort(byTime);
}

export interface Row {
  message: LocalMessage;
  /** show the avatar + name + time line (first message of a run by one author) */
  showHeader: boolean;
  /** a "December 27, 2026" divider to draw above this row */
  dayLabel: string | null;
}

const RUN_GAP_MS = 7 * 60 * 1000;

/** Turn a flat list into display rows: consecutive messages by one author collapse under one header. */
export function toRows(items: LocalMessage[]): Row[] {
  const rows: Row[] = [];
  items.forEach((message, i) => {
    const prev = items[i - 1];
    const day = new Date(message.created_at).toDateString();
    const newDay = !!prev && new Date(prev.created_at).toDateString() !== day;
    const sameRun =
      !!prev &&
      !newDay &&
      prev.author_id === message.author_id &&
      !message.reply_to_id &&
      new Date(message.created_at).getTime() - new Date(prev.created_at).getTime() < RUN_GAP_MS;
    rows.push({ message, showHeader: !sameRun, dayLabel: newDay ? formatDay(message.created_at) : null });
  });
  return rows;
}
