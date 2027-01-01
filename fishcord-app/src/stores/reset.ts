import { useDms } from "./dms";
import { useMessages } from "./messages";
import { useNav } from "./nav";
import { useReadStates } from "./readstates";
import { useRelationships } from "./relationships";
import { useServers } from "./servers";

/** Forget everything chat-related. Called on logout so the next login never sees the previous account's data. */
export function resetChatState() {
  useNav.setState({ selectedServerId: null, selectedChannelId: null, selectedDmId: null, lastChannel: {} });
  useServers.setState({ list: [], details: {}, members: {}, loadError: {} });
  useMessages.setState({ channels: {} });
  useDms.setState({ list: [] });
  useRelationships.setState({ items: [] });
  useReadStates.setState({ selfId: null, lastRead: {}, mentions: {}, latest: {} });
}
