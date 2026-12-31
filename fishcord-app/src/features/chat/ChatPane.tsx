import { Hash, Users } from "lucide-react";
import { Perm, hasPerm, parsePerms } from "@/lib/perms";
import { useNav } from "@/stores/nav";
import { useServers } from "@/stores/servers";
import { MemberList } from "@/features/members/MemberList";
import { Composer } from "./Composer";
import { MessageList } from "./MessageList";

function Centered({ children }: { children: React.ReactNode }) {
  return <main data-part="main" className="flex min-w-0 items-center justify-center p-6 text-center text-sm text-muted-foreground">{children}</main>;
}

export function ChatPane() {
  const serverId = useNav((s) => s.selectedServerId);
  const channelId = useNav((s) => s.selectedChannelId);
  const showMembers = useNav((s) => s.showMembers);
  const toggleMembers = useNav((s) => s.toggleMembers);
  const detail = useServers((s) => (serverId ? s.details[serverId] : undefined));

  if (!serverId) return <Centered>Welcome to fishcord. Pick a server, or create one with the + button.</Centered>;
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
          <MessageList key={channel.id} channelId={channel.id} canReact={canReact} canManage={canManage} />
          <Composer key={"c" + channel.id} channelId={channel.id} channelName={channel.name} canSend={canSend} canAttach={canAttach} />
        </div>
        {showMembers && <MemberList />}
      </div>
    </main>
  );
}
