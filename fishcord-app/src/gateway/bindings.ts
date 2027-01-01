import type { ChannelDto, DmChannelDto, MemberDto, MessageDto, ReadyPayload, RelationshipDto, ServerSummary } from "@/api/types";
import { useDms } from "@/stores/dms";
import { useNav } from "@/stores/nav";
import { useMessages } from "@/stores/messages";
import { useReadStates } from "@/stores/readstates";
import { useRelationships } from "@/stores/relationships";
import { useServers } from "@/stores/servers";
import type { GatewayClient } from "./client";

/**
 * The one place that turns "something happened on the server" into store updates.
 * Components never listen to the socket: they read stores, and this file writes to them.
 */

let refreshTimer: ReturnType<typeof setTimeout> | null = null;

/**
 * Some events (a channel was renamed, a role changed, someone joined) don't say which server they belong
 * to. With a handful of friends the simple answer is fine: re-fetch the server you're looking at, and
 * forget the cached copies of the others so they reload when opened. Bursts are coalesced.
 */
export function refreshServers() {
  if (refreshTimer) return;
  refreshTimer = setTimeout(async () => {
    refreshTimer = null;
    const servers = useServers.getState();
    const current = useNav.getState().selectedServerId;
    useServers.setState((s) => {
      const keep = (o: Record<string, unknown>) => (current && o[current] ? { [current]: o[current] } : {});
      return { details: keep(s.details) as typeof s.details, members: keep(s.members) as typeof s.members };
    });
    if (current) {
      await servers.loadServer(current, true);
      useNav.getState().reconcile();
    }
  }, 250);
}

/** After (re)connecting we may have missed events: re-fetch what's on screen. */
async function resync() {
  const nav = useNav.getState();
  if (nav.selectedServerId) {
    await useServers.getState().loadServer(nav.selectedServerId, true);
    useNav.getState().reconcile();
  }
  const channelId = useNav.getState().selectedChannelId;
  if (channelId) await useMessages.getState().reload(channelId);
}

export function bindGatewayEvents(c: GatewayClient) {
  c.on("READY", (ready: ReadyPayload) => {
    useReadStates.getState().setFromReady(ready.user.id, ready.read_states);
    useDms.getState().setList(ready.dm_channels);
    useReadStates.getState().seedLatest(ready.dm_channels.map((d) => ({ id: d.id, last_message_id: d.last_message_id })));
    void useRelationships.getState().load(); // friends aren't part of the ready snapshot
    useServers.getState().setList(ready.servers as ServerSummary[]);
    void resync();
  });

  // ---- messages
  c.on("MESSAGE_CREATE", (d) => {
    const msg = d as MessageDto;
    useMessages.getState().receive(msg);
    // in a DM the server counts every message from the other person as a mention, so we do too
    const isDm = useDms.getState().list.some((d) => d.id === msg.channel_id);
    if (isDm) useDms.getState().touch(msg.channel_id, msg.id);
    useReadStates.getState().noteMessage(msg, useNav.getState().selectedChannelId === msg.channel_id, isDm);
  });
  c.on("MESSAGE_UPDATE", (d) => useMessages.getState().receive(d as MessageDto));
  c.on("MESSAGE_DELETE", (d) => {
    const { id, channel_id } = d as { id: string; channel_id: string };
    useMessages.getState().remove(channel_id, id);
  });

  // ---- reactions (the event says who; we compare with our own id to know whether it's ours)
  c.on("REACTION_ADD", (d) => useMessages.getState().applyReaction(d, true, useReadStates.getState().selfId));
  c.on("REACTION_REMOVE", (d) => useMessages.getState().applyReaction(d, false, useReadStates.getState().selfId));

  // ---- direct messages and friends
  c.on("DM_CHANNEL_CREATE", (d) => useDms.getState().upsert(d as DmChannelDto));
  c.on("RELATIONSHIP_ADD", (d) => useRelationships.getState().upsert(d as RelationshipDto));
  c.on("RELATIONSHIP_UPDATE", (d) => useRelationships.getState().upsert(d as RelationshipDto));
  c.on("RELATIONSHIP_REMOVE", (d) => useRelationships.getState().removeUser((d as { user_id: string }).user_id));

  // ---- servers, channels, roles, members: refetch what's on screen
  const refetch = () => refreshServers();
  for (const name of [
    "MEMBER_ADD", "MEMBER_UPDATE", "MEMBER_REMOVE", "USER_UPDATE",
    "CHANNEL_CREATE", "CHANNEL_UPDATE", "CHANNEL_DELETE", "CHANNEL_PERMISSIONS_UPDATE",
    "ROLE_CREATE", "ROLE_UPDATE", "ROLE_DELETE",
  ] as const) {
    c.on(name, refetch);
  }

  c.on("SERVER_UPDATE", (d) => {
    const s = d as ServerSummary;
    useServers.getState().addToList({ id: s.id, name: s.name, icon_key: s.icon_key });
  });
  const gone = (d: unknown) => {
    const x = d as { id?: string; server_id?: string };
    const id = x.id ?? x.server_id;
    if (!id) return;
    useServers.getState().removeServer(id);
    useNav.getState().serverGone(id);
  };
  c.on("SERVER_DELETE", gone);
  c.on("SERVER_REMOVE", gone);
}

// re-exported so the types above stay referenced even if a handler is removed later
export type { ChannelDto, MemberDto };
