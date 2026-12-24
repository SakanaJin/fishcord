import type { GatewayEventMap, GatewayEventName } from "./events";

export type GatewayStatus = "disconnected" | "connecting" | "identifying" | "ready" | "reconnecting";

/** The few WebSocket members we use, so tests can pass a fake. */
export interface WebSocketLike {
  onopen: ((ev: unknown) => void) | null;
  onmessage: ((ev: { data: unknown }) => void) | null;
  onclose: ((ev: unknown) => void) | null;
  onerror: ((ev: unknown) => void) | null;
  send(data: string): void;
  close(code?: number, reason?: string): void;
}

export interface GatewayOptions {
  url: string;
  token: string;
  /** injected in tests */
  createSocket?: (url: string) => WebSocketLike;
  minBackoffMs?: number;
  maxBackoffMs?: number;
  random?: () => number;
}

type Handler<K extends GatewayEventName> = (data: GatewayEventMap[K]) => void;

/**
 * One WebSocket for the whole session. It owns the connection lifecycle:
 *   connect -> hello -> identify -> ready -> (heartbeats, events) -> close -> backoff -> reconnect
 * and knows nothing about React or stores. Feed it a url + token and subscribe with on()/onStatus().
 */
export class GatewayClient {
  status: GatewayStatus = "disconnected";

  private ws: WebSocketLike | null = null;
  private stopped = true;
  private attempts = 0;
  private heartbeat: ReturnType<typeof setInterval> | null = null;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private awaitingAck = false;

  private statusListeners = new Set<(s: GatewayStatus) => void>();
  private closeListeners = new Set<(info: { beforeReady: boolean }) => void>();
  private handlers = new Map<GatewayEventName, Set<(d: never) => void>>();

  constructor(private opts: GatewayOptions) {}

  // ---- public API ---------------------------------------------------------------------

  connect() {
    if (!this.stopped) return;
    this.stopped = false;
    this.attempts = 0;
    this.open();
  }

  disconnect() {
    this.stopped = true;
    this.clearTimers();
    const ws = this.ws;
    this.ws = null;
    if (ws) {
      ws.onclose = ws.onmessage = ws.onerror = ws.onopen = null;
      ws.close(1000);
    }
    this.setStatus("disconnected");
  }

  /** Send a frame, e.g. { op: "typing", channel_id }. Silently dropped if we aren't connected. */
  send(frame: object) {
    if (this.status === "ready" && this.ws) this.ws.send(JSON.stringify(frame));
  }

  on<K extends GatewayEventName>(event: K, handler: Handler<K>): () => void {
    let set = this.handlers.get(event);
    if (!set) this.handlers.set(event, (set = new Set()));
    set.add(handler as (d: never) => void);
    return () => set.delete(handler as (d: never) => void);
  }

  onStatus(fn: (s: GatewayStatus) => void): () => void {
    this.statusListeners.add(fn);
    return () => this.statusListeners.delete(fn);
  }

  /** Fires every time the socket closes. `beforeReady` = we never got through identify (maybe a bad token). */
  onClose(fn: (info: { beforeReady: boolean }) => void): () => void {
    this.closeListeners.add(fn);
    return () => this.closeListeners.delete(fn);
  }

  // ---- internals ----------------------------------------------------------------------

  private setStatus(s: GatewayStatus) {
    if (this.status === s) return;
    this.status = s;
    this.statusListeners.forEach((fn) => fn(s));
  }

  private emit<K extends GatewayEventName>(event: K, data: GatewayEventMap[K]) {
    this.handlers.get(event)?.forEach((fn) => (fn as Handler<K>)(data));
  }

  private open() {
    this.setStatus(this.attempts === 0 ? "connecting" : "reconnecting");
    let ws: WebSocketLike;
    try {
      ws = (this.opts.createSocket ?? ((u) => new WebSocket(u) as unknown as WebSocketLike))(this.opts.url);
    } catch {
      this.scheduleReconnect();
      return;
    }
    this.ws = ws;
    let heartbeatMs = 30_000;

    ws.onmessage = (ev) => {
      if (typeof ev.data !== "string") return;
      let frame: { op?: string; t?: string; d?: unknown };
      try {
        frame = JSON.parse(ev.data);
      } catch {
        return;
      }
      switch (frame.op) {
        case "hello": {
          const ms = (frame.d as { heartbeat_interval_ms?: number } | undefined)?.heartbeat_interval_ms;
          if (ms) heartbeatMs = ms;
          this.setStatus("identifying");
          ws.send(JSON.stringify({ op: "identify", token: this.opts.token }));
          break;
        }
        case "ready":
          this.attempts = 0; // a good connection resets the backoff
          this.startHeartbeat(heartbeatMs);
          this.setStatus("ready");
          this.emit("READY", frame.d as GatewayEventMap["READY"]);
          break;
        case "heartbeat_ack":
          this.awaitingAck = false;
          break;
        case "dispatch":
          if (frame.t) this.emit(frame.t as GatewayEventName, frame.d as never);
          break;
      }
    };

    ws.onclose = () => {
      const beforeReady = this.status !== "ready";
      this.clearTimers();
      this.ws = null;
      if (this.stopped) return;
      this.closeListeners.forEach((fn) => fn({ beforeReady }));
      this.scheduleReconnect();
    };
    ws.onerror = () => {
      // a close event always follows an error; reconnecting is handled there
    };
  }

  private startHeartbeat(ms: number) {
    this.awaitingAck = false;
    this.heartbeat = setInterval(() => {
      if (this.awaitingAck) {
        // the server never answered the last heartbeat: the connection is dead but nobody told us
        this.ws?.close(4000, "heartbeat timeout");
        return;
      }
      this.awaitingAck = true;
      this.ws?.send(JSON.stringify({ op: "heartbeat" }));
    }, ms);
  }

  private scheduleReconnect() {
    if (this.stopped) return;
    const min = this.opts.minBackoffMs ?? 1_000;
    const max = this.opts.maxBackoffMs ?? 30_000;
    const base = Math.min(max, min * 2 ** this.attempts);
    const jitter = 0.5 + (this.opts.random ?? Math.random)() / 2; // 50-100% of base, so clients don't stampede
    this.attempts++;
    this.setStatus("reconnecting");
    this.reconnectTimer = setTimeout(() => this.open(), base * jitter);
  }

  private clearTimers() {
    if (this.heartbeat) clearInterval(this.heartbeat);
    if (this.reconnectTimer) clearTimeout(this.reconnectTimer);
    this.heartbeat = this.reconnectTimer = null;
  }
}
