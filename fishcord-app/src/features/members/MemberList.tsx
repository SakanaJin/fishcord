import { useMemo } from "react";
import type { MemberDto, RoleDto } from "@/api/types";
import { Avatar } from "@/components/Avatar";
import { useGateway } from "@/gateway/store";
import { displayName, memberColor } from "@/lib/members";
import { useNav } from "@/stores/nav";
import { useServers } from "@/stores/servers";

const DOT: Record<string, string> = { online: "bg-success", idle: "bg-yellow-500", dnd: "bg-destructive" };

function MemberRow({ m, roles, status }: { m: MemberDto; roles: RoleDto[]; status: string }) {
  const name = displayName(m);
  const offline = status === "offline";
  return (
    <li data-part="member" data-status={status} className={"flex items-center gap-2 rounded-md px-2 py-1 hover:bg-muted/60 " + (offline ? "opacity-50" : "")}>
      <span className="relative">
        <Avatar name={name} avatarKey={m.avatar_key} id={m.id} size={32} />
        {!offline && <span aria-label={status} className={`absolute -right-0.5 -bottom-0.5 h-3 w-3 rounded-full border-2 border-card ${DOT[status] ?? "bg-success"}`} />}
      </span>
      <span className="truncate text-sm" style={{ color: memberColor(m, roles) }}>{name}</span>
      {m.is_bot && <span className="rounded bg-primary px-1 text-[10px] font-bold text-primary-foreground">BOT</span>}
    </li>
  );
}

/** Right-hand column: everyone in the server, split into Online and Offline like Discord. */
export function MemberList() {
  const serverId = useNav((s) => s.selectedServerId);
  const members = useServers((s) => (serverId ? s.members[serverId] : undefined));
  const roles = useServers((s) => (serverId ? s.details[serverId]?.roles : undefined)) ?? [];
  const presences = useGateway((s) => s.presences);

  const { online, offline } = useMemo(() => {
    const byName = (a: MemberDto, b: MemberDto) => displayName(a).localeCompare(displayName(b));
    const all = (members ?? []).slice().sort(byName);
    return { online: all.filter((m) => presences[m.id]), offline: all.filter((m) => !presences[m.id]) };
  }, [members, presences]);

  return (
    <aside data-part="member-list" aria-label="Members" className="w-60 shrink-0 overflow-y-auto border-l bg-card p-2">
      {[["Online", online], ["Offline", offline]].map(([title, list]) =>
        (list as MemberDto[]).length === 0 ? null : (
          <section key={title as string} data-part="member-group">
            <h3 className="px-2 pt-3 pb-1 text-xs font-semibold tracking-wide text-muted-foreground uppercase">{title as string} — {(list as MemberDto[]).length}</h3>
            <ul className="grid gap-0.5">
              {(list as MemberDto[]).map((m) => <MemberRow key={m.id} m={m} roles={roles} status={presences[m.id] ?? "offline"} />)}
            </ul>
          </section>
        ),
      )}
    </aside>
  );
}
