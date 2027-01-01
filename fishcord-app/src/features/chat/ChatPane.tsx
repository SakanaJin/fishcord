import { Hash, Users } from "lucide-react";
import { useMemo } from "react";
import { DmPane } from "@/features/home/DmPane";
import { FriendsPanel } from "@/features/home/FriendsPanel";
import { MemberList } from "@/features/members/MemberList";
import { displayName } from "@/lib/members";
import type { Mentionable } from "@/lib/mentions";
import { Perm, hasPerm, parsePerms } from "@/lib/perms";
import { useDms } from "@/stores/dms";
import { useNav } from "@/stores/nav";
import { useServers } from "@/stores/servers";
import { Composer } from "./Composer";
import { MessageList } from "./MessageList";

function Centered({ children }: { children: React.ReactNode }) {
  return <main data-part="main" className="flex min-w-0 items-center justify-center p-6 text-center text-sm text-muted-foreground">{children}</main>;
}

/** Home: the Friends screen, or one conversation. */
function HomePane() {
  const dmId = useNav((s) => s.selectedDmId);
  const dm = useDms((s) => s.list.find((d) => d.id === dmId));
  return dm ? <DmPane dm={dm} /> : <FriendsPanel />;
}

function ServerPane({ serverId }: { serverId: string }) {
  const channelId = useNav((s) => s.selectedChannelId);
  const showMembers = useNav((s) => s.showMembers);
  const toggleMembers = useNav((s) => s.toggleMembers);
  const detail = useServers((s) => s.details[serverId]);
  const members = useServers((s) => s.members[serverId]);

  const canMentionEveryone = !!detail && hasPerm(parsePerms(detail.permissions), Perm.MENTION_EVERYONE);
  // who the @ autocomplete can offer. Roles and @everyone only if the server would let you use them.
  const mentionables = useMemo<Mentionable[]>(() => {
    if (!detail) return [];
    const users = (members ?? []).map((m): Mentionable => ({ kind: "user", id: m.id, label: displayName(m), sublabel: m.username, avatarKey: m.avatar_key }));
    if (!canMentionEveryone) return users;
    const roles = detail.roles.filter((r) => r.id !== serverId).map((r): Mentionable => ({ kind: "role", id: r.id, label: r.name }));
    return [...users, { kind: "everyone", id: "everyone", label: "everyone", sublabel: "Notify everyone in this server" }, ...roles];
  }, [detail, members, canMentionEveryone, serverId]);

  if (!detail) return <Centered>Loading…</Centered>;
  const channel = detail.channels.find((c) => c.id === channelId && c.kind === "text");
  if (!channel) return <Centered>This server has no text channels you can see.</Centered>;

  // Server-level permission only. A per-channel overwrite that denies sending isn't known to the client
  // yet; the server still enforces it, and a rejected message shows up as "Couldn't send. Retry".
  const perms = parsePerms(detail.permissions);
  const canSend = hasPerm(perms, Perm.SEND_MESSAGES);
  const canAttach = hasPerm(perms, Perm.ATTACH_FILES);
  const canReact = hasPerm(perms, Perm.ADD_REACTIONS);
  const canManage = hasPerm(perms, Perm.MANAGE_MESSAGES);

  return (
    <main data-part="main" className="flex min-h-0 min-w-0 flex-col">
      <header data-part="channel-header" className="flex h-12 items-center gap-2 border-b px-4">
        <Hash className="h-5 w-5 text-muted-foreground" />
        <h1 className="font-semibold">{channel.name}</h1>
        {channel.topic && <span className="truncate border-l pl-3 text-sm text-muted-foreground">{channel.topic}</span>}
        <button
          aria-label="Toggle member list"
          aria-pressed={showMembers}
          title="Members"
          onClick={toggleMembers}
          className={"ml-auto rounded-md p-1.5 hover:bg-muted " + (showMembers ? "text-foreground" : "text-muted-foreground")}
        >
          <Users className="h-5 w-5" />
        </button>
      </header>
      {/* body row: chat on the left, member list on the right, both under the one header */}
      <div className="flex min-h-0 flex-1">
        <div data-part="chat-body" className="flex min-h-0 min-w-0 flex-1 flex-col">
          {/* key={channel.id}: switching channels remounts the list, so scroll position and loading state start fresh */}
          <MessageList key={channel.id} channelId={channel.id} members={members} roles={detail.roles} canReact={canReact} canManage={canManage} />
          <Composer key={"c" + channel.id} channelId={channel.id} channelName={channel.name} canSend={canSend} canAttach={canAttach} mentionables={mentionables} />
        </div>
        {showMembers && <MemberList />}
      </div>
    </main>
  );
}

export function ChatPane() {
  const serverId = useNav((s) => s.selectedServerId);
  return serverId ? <ServerPane key={serverId} serverId={serverId} /> : <HomePane />;
}
