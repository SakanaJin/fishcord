import { create } from "zustand";
import type { PresenceDto, ReadyPayload } from "@/api/types";
import { gatewayUrl } from "@/lib/endpoints";
import { useSettings } from "@/stores/settings";
import { bindGatewayEvents } from "./bindings";
import { GatewayClient, type GatewayStatus } from "./client";

interface GatewayState {
  status: GatewayStatus;
  /** the snapshot from the last "ready"; null until we've connected once */
  ready: ReadyPayload | null;
  /** user id -> status; anyone missing is offline */
  presences: Record<string, PresenceDto["status"]>;
}

export const useGateway = create<GatewayState>()(() => ({
  status: "disconnected",
  ready: null,
  presences: {},
}));

let client: GatewayClient | null = null;

/** Open the socket for this session. `onClosedBeforeReady` lets the caller check if the token is still good. */
export function startGateway(token: string, onClosedBeforeReady: () => void) {
  stopGateway();
  const c = new GatewayClient({ url: gatewayUrl(useSettings.getState().apiBase), token });
  client = c;

  c.onStatus((status) => useGateway.setState({ status }));
  c.onClose(({ beforeReady }) => {
    if (beforeReady) onClosedBeforeReady();
  });
  c.on("READY", (ready) => {
    const presences: GatewayState["presences"] = {};
    for (const p of ready.presences) presences[p.user_id] = p.status;
    useGateway.setState({ ready, presences });
    // statuses aren't stored on the server, so tell it ours every time we connect
    const mine = useSettings.getState().presence;
    if (mine !== "online") c.send({ op: "set_status", status: mine });
  });
  c.on("PRESENCE_UPDATE", ({ user_id, status }) => {
    useGateway.setState((s) => {
      const presences = { ...s.presences };
      if (status === "offline") delete presences[user_id];
      else presences[user_id] = status;
      return { presences };
    });
  });
  bindGatewayEvents(c);
  c.connect();
}

export function stopGateway() {
  client?.disconnect();
  client = null;
  useGateway.setState({ status: "disconnected", ready: null, presences: {} });
}

/** For UI that needs to send frames (typing, set_status). */
export function sendGateway(frame: object) {
  client?.send(frame);
}
