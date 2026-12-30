import { ChannelSidebar } from "@/features/channels/ChannelSidebar";
import { ChatPane } from "@/features/chat/ChatPane";
import { MemberList } from "@/features/members/MemberList";
import { ServerRail } from "@/features/servers/ServerRail";
import { useNav } from "@/stores/nav";

/** The Discord-style layout: server rail | channel sidebar | chat | member list. */
export function AppShell() {
  const inServer = useNav((s) => s.selectedServerId !== null);
  const showMembers = useNav((s) => s.showMembers);
  const withMembers = inServer && showMembers;

  return (
    <div
      data-part="app-shell"
      className="grid h-full"
      style={{
        gridTemplateColumns: `4.5rem 15rem minmax(0,1fr)${withMembers ? " 15rem" : ""}`,
      }}
    >
      <ServerRail />
      <ChannelSidebar />
      <ChatPane />
      {withMembers && <MemberList />}
    </div>
  );
}
