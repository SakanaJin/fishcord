import { Hash, Volume2 } from "lucide-react";
import { useMemo } from "react";
import type { ChannelDto } from "@/api/types";
import { cn } from "@/lib/utils";
import { Perm, hasPerm, parsePerms } from "@/lib/perms";
import { UserPanel } from "@/features/members/UserPanel";
import { useNav } from "@/stores/nav";
import { isUnread, useReadStates } from "@/stores/readstates";
import { useServers } from "@/stores/servers";
import { HomeSidebar } from "@/features/home/HomeSidebar";
import { InviteDialog } from "./InviteDialog";

function TextChannel({ channel }: { channel: ChannelDto }) {
  const selected = useNav((s) => s.selectedChannelId === channel.id);
  const selectChannel = useNav((s) => s.selectChannel);
  const unread = useReadStates((s) => isUnread(s, channel.id));
  const mentions = useReadStates((s) => s.mentions[channel.id] ?? 0);
  return (
    <button
      data-part="channel-item"
      data-selected={selected}
      data-unread={unread}
      onClick={() => selectChannel(channel.id)}
      className={cn(
        "flex w-full items-center gap-1.5 rounded-md px-2 py-1 text-left text-sm",
        selected ? "bg-muted text-foreground" : "text-muted-foreground hover:bg-muted/60 hover:text-foreground",
        unread && !selected && "font-semibold text-foreground",
      )}
    >
      <Hash className="h-4 w-4 shrink-0" />
      <span className="flex-1 truncate">{channel.name}</span>
      {mentions > 0 && (
        <span data-part="mention-badge" aria-label={`${mentions} mentions`} className="rounded-full bg-destructive px-1.5 text-xs font-bold text-destructive-foreground">
          {mentions}
        </span>
      )}
    </button>
  );
}

/** Voice channels are listed so the layout matches Discord; joining them comes with the voice batch. */
function VoiceChannel({ channel }: { channel: ChannelDto }) {
  return (
    <div data-part="channel-item" data-kind="voice" title="Voice is coming soon" className="flex items-center gap-1.5 rounded-md px-2 py-1 text-sm text-muted-foreground/70">
      <Volume2 className="h-4 w-4 shrink-0" />
      <span className="truncate">{channel.name}</span>
    </div>
  );
}

function ServerSidebar() {
  const serverId = useNav((s) => s.selectedServerId);
  const detail = useServers((s) => (serverId ? s.details[serverId] : undefined));
  const loadError = useServers((s) => (serverId ? s.loadError[serverId] : undefined));

  // Categories in order, each with the channels under it. If the backend doesn't send parent_id yet,
  // fall back to two groups by kind so the sidebar is still usable.
  const groups = useMemo(() => {
    if (!detail) return [];
    const byPos = (a: ChannelDto, b: ChannelDto) => a.position - b.position;
    const real = detail.channels.filter((c) => c.kind !== "category").sort(byPos);
    const cats = detail.channels.filter((c) => c.kind === "category").sort(byPos);
    if (!detail.channels.some((c) => c.parent_id !== undefined)) {
      const text = real.filter((c) => c.kind === "text");
      const voice = real.filter((c) => c.kind === "voice");
      return [
        ...(text.length ? [{ key: "text", title: "Text Channels", channels: text }] : []),
        ...(voice.length ? [{ key: "voice", title: "Voice Channels", channels: voice }] : []),
      ];
    }
    const catIds = new Set(cats.map((c) => c.id));
    const loose = real.filter((c) => !c.parent_id || !catIds.has(c.parent_id));
    return [
      ...(loose.length ? [{ key: "loose", title: null as string | null, channels: loose }] : []),
      ...cats.map((cat) => ({ key: cat.id, title: cat.name as string | null, channels: real.filter((c) => c.parent_id === cat.id) })),
    ];
  }, [detail]);

  const canInvite = detail ? hasPerm(parsePerms(detail.permissions), Perm.CREATE_INVITE) : false;

  return (
    <aside data-part="sidebar" className="flex min-h-0 flex-col border-r bg-card">
      <header data-part="sidebar-header" className="flex h-12 items-center justify-between border-b px-3">
        <h2 className="truncate font-semibold">{serverId ? (detail?.name ?? "Loading…") : "Home"}</h2>
        {serverId && canInvite && <InviteDialog serverId={serverId} />}
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto p-2">
        {!serverId && (
          <p className="p-2 text-sm text-muted-foreground">
            Pick a server on the left, or use + to create one or join with an invite code.
          </p>
        )}
        {serverId && loadError && <p role="alert" className="p-2 text-sm text-destructive">{loadError}</p>}
        {groups.map(({ key, title, channels }) => (
          <section key={key} data-part="channel-category" className="mb-3">
            {title && <h3 className="px-1 pb-1 text-xs font-semibold tracking-wide text-muted-foreground uppercase">{title}</h3>}
            <div className="grid gap-0.5">
              {channels.map((c) => (c.kind === "voice" ? <VoiceChannel key={c.id} channel={c} /> : <TextChannel key={c.id} channel={c} />))}
            </div>
          </section>
        ))}
      </div>
      <UserPanel />
    </aside>
  );
}

/** Left column: a server's channels, or on Home your conversations. */
export function ChannelSidebar() {
  const serverId = useNav((s) => s.selectedServerId);
  return serverId ? <ServerSidebar /> : <HomeSidebar />;
}
