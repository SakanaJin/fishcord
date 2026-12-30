import { ChannelSidebar } from "@/features/channels/ChannelSidebar";
import { ChatPane } from "@/features/chat/ChatPane";
import { ServerRail } from "@/features/servers/ServerRail";

/**
 * The Discord-style layout: server rail | channel sidebar | chat (which holds the member list).
 * The row is pinned to the window height, so only the message list and the sidebars scroll, never the page.
 */
export function AppShell() {
  return (
    <div
      data-part="app-shell"
      className="grid h-full overflow-hidden"
      style={{ gridTemplateColumns: "4.5rem 15rem minmax(0,1fr)", gridTemplateRows: "minmax(0,1fr)" }}
    >
      <ServerRail />
      <ChannelSidebar />
      <ChatPane />
    </div>
  );
}
