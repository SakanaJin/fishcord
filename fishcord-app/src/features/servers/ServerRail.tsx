import { Home, Plus } from "lucide-react";
import { Avatar } from "@/components/Avatar";
import { useDms } from "@/stores/dms";
import { useNav } from "@/stores/nav";
import { useReadStates } from "@/stores/readstates";
import { useServers } from "@/stores/servers";
import { AddServerDialog } from "./AddServerDialog";

const railButton =
  "flex h-11 w-11 items-center justify-center rounded-xl bg-muted text-foreground transition-colors hover:bg-primary hover:text-primary-foreground " +
  "data-[selected=true]:bg-primary data-[selected=true]:text-primary-foreground";

/** The narrow column on the far left: home, then one button per server, then "+". */
export function ServerRail() {
  const list = useServers((s) => s.list);
  const selected = useNav((s) => s.selectedServerId);
  const selectServer = useNav((s) => s.selectServer);
  const dms = useDms((s) => s.list);
  const unreadDms = useReadStates((s) => dms.reduce((n, d) => n + (s.mentions[d.id] ?? 0), 0));

  return (
    <nav data-part="server-rail" aria-label="Servers" className="flex flex-col items-center gap-2 overflow-y-auto bg-card py-3">
      <button data-part="rail-home" data-selected={selected === null} title="Home" aria-label="Home" className={railButton + " relative"} onClick={() => void selectServer(null)}>
        <Home className="h-5 w-5" />
        {unreadDms > 0 && (
          <span data-part="rail-badge" aria-label={`${unreadDms} unread direct messages`} className="absolute -right-1 -bottom-1 rounded-full bg-destructive px-1.5 text-xs font-bold text-destructive-foreground">{unreadDms}</span>
        )}
      </button>
      <hr className="w-8 border-border" />
      {list.map((s) => (
        <button
          key={s.id}
          data-part="rail-item"
          data-selected={selected === s.id}
          title={s.name}
          aria-label={s.name}
          className={railButton + " overflow-hidden"}
          onClick={() => void selectServer(s.id)}
        >
          <Avatar name={s.name} avatarKey={s.icon_key} id={s.id} size={44} className="rounded-none" />
        </button>
      ))}
      <AddServerDialog
        trigger={
          <button data-part="rail-add" title="Add a server" aria-label="Add a server" className={railButton}>
            <Plus className="h-5 w-5" />
          </button>
        }
      />
    </nav>
  );
}
