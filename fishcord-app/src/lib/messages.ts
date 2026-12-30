import type { MessageDto } from "@/api/types";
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

/** Insert or replace one message (a live event, or the server confirming a pending one). */
export function upsert(items: LocalMessage[], msg: LocalMessage): LocalMessage[] {
  const key = messageKey(msg);
  const i = items.findIndex((m) => messageKey(m) === key || m.id === msg.id);
  if (i >= 0) {
    const next = items.slice();
    next[i] = msg;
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
