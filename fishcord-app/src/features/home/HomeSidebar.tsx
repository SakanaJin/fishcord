import { Users } from "lucide-react";
import { AvatarWithStatus } from "@/components/AvatarWithStatus";
import { useGateway } from "@/gateway/store";
import { cn } from "@/lib/utils";
import { UserPanel } from "@/features/members/UserPanel";
import { useDms } from "@/stores/dms";
import { useNav } from "@/stores/nav";
import { isUnread, useReadStates } from "@/stores/readstates";
import { ofKind, useRelationships } from "@/stores/relationships";
import type { DmChannelDto } from "@/api/types";

function DmItem({ dm }: { dm: DmChannelDto }) {
  const selected = useNav((s) => s.selectedDmId === dm.id);
  const selectDm = useNav((s) => s.selectDm);
  const unread = useReadStates((s) => isUnread(s, dm.id));
  const count = useReadStates((s) => s.mentions[dm.id] ?? 0);
  const status = useGateway((s) => s.presences[dm.user.id] ?? "offline");
  const name = dm.user.display_name ?? dm.user.username;
  return (
    <button
      data-part="dm-item"
      data-selected={selected}
      data-unread={unread}
      onClick={() => selectDm(dm.id)}
      className={cn(
        "flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm",
        selected ? "bg-muted text-foreground" : "text-muted-foreground hover:bg-muted/60 hover:text-foreground",
        unread && !selected && "font-semibold text-foreground",
      )}
    >
      <AvatarWithStatus name={name} avatarKey={dm.user.avatar_key} id={dm.user.id} size={32} status={status} />
      <span className="flex-1 truncate">{name}</span>
      {count > 0 && (
        <span data-part="mention-badge" aria-label={`${count} unread`} className="rounded-full bg-destructive px-1.5 text-xs font-bold text-destructive-foreground">{count}</span>
      )}
    </button>
  );
}

/** Home's left column: the Friends button, then your direct messages, most recent first. */
export function HomeSidebar() {
  const dms = useDms((s) => s.list);
  const friendsOpen = useNav((s) => s.selectedDmId === null);
  const selectDm = useNav((s) => s.selectDm);
  const incoming = useRelationships((s) => ofKind(s.items, "pending_in").length);

  return (
    <aside data-part="sidebar" className="flex min-h-0 flex-col border-r bg-card">
      <header data-part="sidebar-header" className="flex h-12 items-center border-b px-3">
        <h2 className="font-semibold">Home</h2>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto p-2">
        <button
          data-part="friends-item"
          data-selected={friendsOpen}
          onClick={() => selectDm(null)}
          className={cn(
            "flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm",
            friendsOpen ? "bg-muted text-foreground" : "text-muted-foreground hover:bg-muted/60 hover:text-foreground",
          )}
        >
          <Users className="h-5 w-5 shrink-0" />
          <span className="flex-1">Friends</span>
          {incoming > 0 && <span aria-label={`${incoming} friend requests`} className="rounded-full bg-destructive px-1.5 text-xs font-bold text-destructive-foreground">{incoming}</span>}
        </button>
        <h3 className="px-2 pt-4 pb-1 text-xs font-semibold tracking-wide text-muted-foreground uppercase">Direct messages</h3>
        <div className="grid gap-0.5">{dms.map((dm) => <DmItem key={dm.id} dm={dm} />)}</div>
        {dms.length === 0 && (
          <p className="p-2 text-sm text-muted-foreground">No conversations yet. Message a friend, or click someone's name in a server.</p>
        )}
      </div>
      <UserPanel />
    </aside>
  );
}
