import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { GatewayClient, type WebSocketLike } from "./client";

class FakeSocket implements WebSocketLike {
  onopen: WebSocketLike["onopen"] = null;
  onmessage: WebSocketLike["onmessage"] = null;
  onclose: WebSocketLike["onclose"] = null;
  onerror: WebSocketLike["onerror"] = null;
  sent: any[] = [];
  closed: number | undefined;
  send(d: string) { this.sent.push(JSON.parse(d)); }
  close(code?: number) { this.closed = code; this.onclose?.({}); }
  // helpers the tests use to play the server
  serverSays(frame: object) { this.onmessage?.({ data: JSON.stringify(frame) }); }
  serverHangsUp() { this.onclose?.({}); }
}

const READY = { user: { id: "u1" }, servers: [], dm_channels: [], read_states: [], presences: [] };

function setup(extra: Partial<ConstructorParameters<typeof GatewayClient>[0]> = {}) {
  const sockets: FakeSocket[] = [];
  const client = new GatewayClient({
    url: "ws://test/gateway",
    token: "tok",
    createSocket: () => { const s = new FakeSocket(); sockets.push(s); return s; },
    random: () => 1, // no jitter: delay == base
    ...extra,
  });
  return { client, sockets };
}
const hello = (s: FakeSocket, ms = 30_000) => s.serverSays({ op: "hello", d: { heartbeat_interval_ms: ms } });

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("GatewayClient", () => {
  it("identifies after hello and becomes ready", () => {
    const { client, sockets } = setup();
    const statuses: string[] = [];
    client.onStatus((s) => statuses.push(s));
    const onReady = vi.fn();
    client.on("READY", onReady);

    client.connect();
    expect(client.status).toBe("connecting");
    hello(sockets[0]);
    expect(sockets[0].sent).toEqual([{ op: "identify", token: "tok" }]);
    sockets[0].serverSays({ op: "ready", d: READY });

    expect(statuses).toEqual(["connecting", "identifying", "ready"]);
    expect(onReady).toHaveBeenCalledWith(READY);
  });

  it("delivers dispatch events to the right handlers and unsubscribes", () => {
    const { client, sockets } = setup();
    const a = vi.fn(), b = vi.fn();
    const offA = client.on("MESSAGE_CREATE", a);
    client.on("TYPING_START", b);
    client.connect(); hello(sockets[0]); sockets[0].serverSays({ op: "ready", d: READY });

    sockets[0].serverSays({ op: "dispatch", t: "MESSAGE_CREATE", d: { id: "m1" } });
    expect(a).toHaveBeenCalledWith({ id: "m1" });
    expect(b).not.toHaveBeenCalled();
    offA();
    sockets[0].serverSays({ op: "dispatch", t: "MESSAGE_CREATE", d: { id: "m2" } });
    expect(a).toHaveBeenCalledTimes(1);
  });

  it("ignores garbage frames", () => {
    const { client, sockets } = setup();
    client.connect();
    sockets[0].onmessage?.({ data: "not json" });
    sockets[0].onmessage?.({ data: new ArrayBuffer(2) });
    expect(client.status).toBe("connecting");
  });

  it("sends a heartbeat every interval and reconnects when one goes unanswered", () => {
    const { client, sockets } = setup();
    client.connect(); hello(sockets[0], 1000); sockets[0].serverSays({ op: "ready", d: READY });

    vi.advanceTimersByTime(1000);
    expect(sockets[0].sent.at(-1)).toEqual({ op: "heartbeat" });
    sockets[0].serverSays({ op: "heartbeat_ack" });
    vi.advanceTimersByTime(1000);
    expect(sockets[0].sent.filter((f) => f.op === "heartbeat")).toHaveLength(2);

    // second heartbeat is never acked: the next tick declares the connection dead
    vi.advanceTimersByTime(1000);
    expect(sockets[0].closed).toBe(4000);
    expect(client.status).toBe("reconnecting");
  });

  it("reconnects with exponential backoff, and resets the backoff after a good connection", () => {
    const { client, sockets } = setup();
    client.connect();
    sockets[0].serverHangsUp();
    expect(client.status).toBe("reconnecting");

    vi.advanceTimersByTime(999); expect(sockets).toHaveLength(1);
    vi.advanceTimersByTime(1);   expect(sockets).toHaveLength(2); // after 1s
    sockets[1].serverHangsUp();
    vi.advanceTimersByTime(1999); expect(sockets).toHaveLength(2);
    vi.advanceTimersByTime(1);   expect(sockets).toHaveLength(3); // after 2s

    hello(sockets[2]); sockets[2].serverSays({ op: "ready", d: READY });
    sockets[2].serverHangsUp();
    vi.advanceTimersByTime(1000);
    expect(sockets).toHaveLength(4); // back to 1s, not 4s
  });

  it("caps the backoff", () => {
    const { client, sockets } = setup({ maxBackoffMs: 5_000 });
    client.connect();
    for (let i = 0; i < 6; i++) { sockets.at(-1)!.serverHangsUp(); vi.advanceTimersByTime(5_000); }
    const n = sockets.length;
    sockets.at(-1)!.serverHangsUp();
    vi.advanceTimersByTime(5_000);
    expect(sockets.length).toBe(n + 1);
  });

  it("tells listeners when it closed before ready (possible bad token)", () => {
    const { client, sockets } = setup();
    const closes: boolean[] = [];
    client.onClose((i) => closes.push(i.beforeReady));
    client.connect(); hello(sockets[0]);
    sockets[0].serverHangsUp(); // server rejected identify
    vi.advanceTimersByTime(1000);
    hello(sockets[1]); sockets[1].serverSays({ op: "ready", d: READY });
    sockets[1].serverHangsUp();
    expect(closes).toEqual([true, false]);
  });

  it("disconnect() stops everything and never reconnects", () => {
    const { client, sockets } = setup();
    client.connect(); hello(sockets[0], 1000); sockets[0].serverSays({ op: "ready", d: READY });
    client.disconnect();
    expect(client.status).toBe("disconnected");
    vi.advanceTimersByTime(120_000);
    expect(sockets).toHaveLength(1);
    expect(sockets[0].sent.filter((f) => f.op === "heartbeat")).toHaveLength(0);
  });

  it("send() only works once ready", () => {
    const { client, sockets } = setup();
    client.connect(); hello(sockets[0]);
    client.send({ op: "typing", channel_id: "c1" });
    expect(sockets[0].sent.some((f) => f.op === "typing")).toBe(false);
    sockets[0].serverSays({ op: "ready", d: READY });
    client.send({ op: "typing", channel_id: "c1" });
    expect(sockets[0].sent.at(-1)).toEqual({ op: "typing", channel_id: "c1" });
  });

  it("keeps retrying if the socket can't even be created", () => {
    let calls = 0;
    const client = new GatewayClient({
      url: "x", token: "t", random: () => 1,
      createSocket: () => { calls++; throw new Error("bad url"); },
    });
    client.connect();
    vi.advanceTimersByTime(1000);
    expect(calls).toBe(2);
    client.disconnect();
  });
});
