import { useMemo } from "react";
import type { MemberDto, RoleDto } from "@/api/types";
import { AvatarWithStatus } from "@/components/AvatarWithStatus";
import { useGateway } from "@/gateway/store";
import { displayName, memberColor } from "@/lib/members";
import { useNav } from "@/stores/nav";
import { useServers } from "@/stores/servers";
import { UserCard } from "./UserCard";

function MemberRow({ m, roles, status }: { m: MemberDto; roles: RoleDto[]; status: string }) {
  const name = displayName(m);
  const offline = status === "offline";
  return (
    <li data-part="member" data-status={status} className={offline ? "opacity-50" : ""}>
      <UserCard user={m}>
        <button type="button" className="flex w-full items-center gap-2 rounded-md px-2 py-1 text-left hover:bg-muted/60">
          <AvatarWithStatus name={name} avatarKey={m.avatar_key} id={m.id} size={32} status={status} />
          <span className="truncate text-sm" style={{ color: memberColor(m, roles) }}>{name}</span>
          {m.is_bot && <span className="rounded bg-primary px-1 text-[10px] font-bold text-primary-foreground">BOT</span>}
        </button>
      </UserCard>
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
