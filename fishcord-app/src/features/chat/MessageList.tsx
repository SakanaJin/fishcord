import { useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { toRows } from "@/lib/messages";
import { useMessages } from "@/stores/messages";
import { useNav } from "@/stores/nav";
import { useReadStates } from "@/stores/readstates";
import { useServers } from "@/stores/servers";
import { useSession } from "@/stores/session";
import { MessageItem } from "./MessageItem";
import type { Lookups } from "./MessageContent";

const NEAR_BOTTOM_PX = 80;
const NEAR_TOP_PX = 120;

/** The scrolling history. Mounted with key=channelId, so each channel gets a fresh scroll state. */
export function MessageList({ channelId }: { channelId: string }) {
  const serverId = useNav((s) => s.selectedServerId);
  const state = useMessages((s) => s.channels[channelId]);
  const members = useServers((s) => (serverId ? s.members[serverId] : undefined));
  const roles = useServers((s) => (serverId ? s.details[serverId]?.roles : undefined));
  const selfId = useSession((s) => s.user?.id ?? null);

  const ref = useRef<HTMLDivElement>(null);
  const stick = useRef(true); // is the user at the bottom? then new messages keep it pinned there
  const anchor = useRef<{ height: number; top: number } | null>(null); // used to keep position while older messages load above

  useEffect(() => {
    void useMessages.getState().open(channelId);
  }, [channelId]);

  const lookups: Lookups = useMemo(
    () => ({
      members: new Map((members ?? []).map((m) => [m.id, m])),
      roles: new Map((roles ?? []).map((r) => [r.id, r])),
    }),
    [members, roles],
  );
  const items = state?.items;
  const rows = useMemo(() => toRows(items ?? []), [items]);

  // after the list changes: keep the viewport where the user was
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    if (anchor.current) {
      el.scrollTop = el.scrollHeight - anchor.current.height + anchor.current.top;
      anchor.current = null;
    } else if (stick.current) {
      el.scrollTop = el.scrollHeight;
    }
  }, [rows]);

  // mark the newest confirmed message as read while this channel is on screen
  const newestId = useMemo(() => [...(items ?? [])].reverse().find((m) => !m.pending && !m.failed)?.id, [items]);
  useEffect(() => {
    if (newestId && document.visibilityState === "visible") useReadStates.getState().markRead(channelId, newestId);
  }, [channelId, newestId]);

  function onScroll() {
    const el = ref.current;
    if (!el) return;
    stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < NEAR_BOTTOM_PX;
    const s = useMessages.getState().channels[channelId];
    if (el.scrollTop < NEAR_TOP_PX && s?.hasMore && !s.loading && !anchor.current) {
      anchor.current = { height: el.scrollHeight, top: el.scrollTop };
      void useMessages.getState().loadOlder(channelId);
    }
  }

  const retry = (nonce: string) => void useMessages.getState().retry(channelId, nonce);
  const discard = (nonce: string) => useMessages.getState().discard(channelId, nonce);

  return (
    <div ref={ref} onScroll={onScroll} data-part="message-list" className="min-h-0 flex-1 overflow-y-auto py-4">
      {state?.loading && !state.loaded && <p className="p-4 text-sm text-muted-foreground">Loading messages…</p>}
      {state?.error && (
        <p role="alert" className="p-4 text-sm text-destructive">
          {state.error}{" "}
          <button className="underline" onClick={() => void useMessages.getState().reload(channelId)}>Try again</button>
        </p>
      )}
      {state?.loaded && !state.hasMore && <p className="px-4 pb-2 text-sm text-muted-foreground">This is the start of the channel.</p>}
      {state?.loading && state.loaded && <p className="px-4 pb-2 text-xs text-muted-foreground">Loading older messages…</p>}
      {state?.loaded && rows.length === 0 && <p className="px-4 text-sm text-muted-foreground">No messages yet. Say hi!</p>}
      {rows.map((row) => (
        <div key={row.message.snowflake_id ?? row.message.id}>
          {row.dayLabel && (
            <div data-part="day-divider" className="mx-4 my-3 flex items-center gap-3 text-xs text-muted-foreground">
              <hr className="flex-1" /> {row.dayLabel} <hr className="flex-1" />
            </div>
          )}
          <MessageItem row={row} lookups={lookups} roles={roles ?? []} selfId={selfId} onRetry={retry} onDiscard={discard} />
        </div>
      ))}
    </div>
  );
}
