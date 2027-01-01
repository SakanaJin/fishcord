// @vitest-environment jsdom
// Friends, blocking and direct messages, through the real <App/> against a fake backend and socket.
import { StrictMode } from "react";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const USER = { id: "u1", username: "sakana", display_name: "Sakana", avatar_key: null, is_bot: false, created_at: "2026-01-01T00:00:00Z" };
const OTHER = { id: "u2", username: "tuna", display_name: "Tuna", avatar_key: null, is_bot: false, created_at: "2026-01-01T00:00:00Z" };
const THIRD = { id: "u3", username: "shark", display_name: "Shark", avatar_key: null, is_bot: false, created_at: "2026-01-01T00:00:00Z" };
const READY = {
  user: USER,
  servers: [{ id: "s1", owner_id: "u1", name: "The Aquarium", icon_key: null, created_at: "2026-01-01T00:00:00Z" }],
  dm_channels: [], read_states: [], presences: [{ user_id: "u2", status: "online" }],
};

class FakeSocket {
  static all: FakeSocket[] = [];
  onopen: any = null; onmessage: any = null; onclose: any = null; onerror: any = null;
  sent: any[] = [];
  constructor(public url: string) { FakeSocket.all.push(this); }
  send(d: string) { this.sent.push(JSON.parse(d)); }
  close() { this.onclose?.({}); }
  says(frame: object) { act(() => this.onmessage?.({ data: JSON.stringify(frame) })); }
}

type Reply = { status?: number; data?: unknown; errors?: string[]; form?: Record<string, string[]> };
let routes: Record<string, (body: any, headers: Headers) => Reply>;
let calls: { key: string; body: any }[];

beforeEach(() => {
  FakeSocket.all = []; calls = []; routes = {};
  localStorage.clear();
  vi.resetModules();
  vi.stubGlobal("WebSocket", FakeSocket);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener() {}, removeEventListener() {} }));
  vi.stubGlobal("fetch", async (url: string, init: RequestInit) => {
    const key = `${init.method} ${new URL(url).pathname.replace("/api/v1", "")}`;
    const headers = new Headers(init.headers);
    const body = init.body instanceof FormData ? init.body : init.body ? JSON.parse(init.body as string) : undefined;
    calls.push({ key, body });
    const r = routes[key]?.(body, headers) ?? { status: 404, errors: ["not found"] };
    const bad = (r.status ?? 200) >= 400 || !!r.errors?.length || !!r.form;
    return new Response(JSON.stringify({ has_errors: bad, errors: r.errors ?? [], form_errors: r.form ?? {}, data: r.data ?? null }), { status: r.status ?? 200 });
  });
});
afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

const mk = (id: string, author: string, content: string, minute: number, channel = "d1", extra: Record<string, unknown> = {}) => ({
  id, snowflake_id: null, channel_id: channel, author_id: author, content, reply_to_id: null, pinned: false,
  edited_at: null, created_at: `2026-12-27T12:0${minute}:00Z`, attachments: [], reactions: [], ...extra,
});
const dm = (id = "d1", last: string | null = null) => ({ id, user: OTHER, last_message_id: last });

/** Log in and deliver the ready snapshot. You land on Home (the Friends screen). */
async function signIn(opts: { dms?: unknown[]; rels?: unknown[]; readStates?: unknown[] } = {}) {
  routes["POST /auth/login"] = () => ({ data: { token: "tok", user: USER } });
  routes["GET /relationships"] = () => ({ data: opts.rels ?? [] });
  const user = userEvent.setup();
  const { default: App } = await import("./App");
  render(<StrictMode><App /></StrictMode>);
  await user.type(await screen.findByLabelText("Email"), "me@x.com");
  await user.type(screen.getByLabelText("Password"), "hunter22");
  await user.click(screen.getByRole("button", { name: "Log in" }));
  await screen.findByText("Sakana");
  await waitFor(() => expect(FakeSocket.all.length).toBeGreaterThan(0));
  const ws = FakeSocket.all.at(-1)!;
  ws.says({ op: "hello", d: { heartbeat_interval_ms: 30000 } });
  ws.says({ op: "ready", d: { ...READY, dm_channels: opts.dms ?? [], read_states: opts.readStates ?? [] } });
  return { user, ws };
}
const tab = (name: RegExp | string) => screen.getByRole("tab", { name });

describe("friends", () => {
  it("shows pending requests with a badge, accepts one, and follows live removals", async () => {
    const { user, ws } = await signIn({ rels: [{ user: OTHER, kind: "pending_in" }, { user: THIRD, kind: "friend" }] });
    expect(await screen.findByText("Shark")).toBeTruthy(); // All tab is the default
    expect(screen.queryByText("Tuna")).toBeNull(); // not a friend yet
    expect(screen.getByLabelText("1 incoming")).toBeTruthy();
    expect(screen.getByLabelText("1 friend requests")).toBeTruthy(); // and on the sidebar's Friends button

    routes["PUT /relationships/u2"] = () => ({ data: null });
    await user.click(tab(/Pending/));
    expect(screen.getByText("Incoming friend request")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Accept Tuna" }));
    expect(calls.some((c) => c.key === "PUT /relationships/u2")).toBe(true);

    await user.click(tab("All"));
    expect(await screen.findByText("Tuna")).toBeTruthy();
    expect(screen.queryByLabelText(/incoming/)).toBeNull();

    ws.says({ op: "dispatch", t: "RELATIONSHIP_REMOVE", d: { user_id: "u3" } }); // Shark unfriended us
    await waitFor(() => expect(screen.queryByText("Shark")).toBeNull());
  });

  it("adds a friend by username, and says so when nobody has that name", async () => {
    routes["POST /relationships"] = (b) => (b.username === "tuna" ? { data: { user: OTHER, kind: "pending_out" } } : { status: 404, errors: ["not found"] });
    const { user } = await signIn();
    await user.click(tab("Add friend"));
    await user.type(screen.getByLabelText("Username"), "nobody");
    await user.click(screen.getByRole("button", { name: "Send friend request" }));
    expect(await screen.findByText("No user with that username.")).toBeTruthy();

    await user.clear(screen.getByLabelText("Username"));
    await user.type(screen.getByLabelText("Username"), " tuna ");
    await user.click(screen.getByRole("button", { name: "Send friend request" }));
    expect(await screen.findByText("Friend request sent to tuna.")).toBeTruthy();
    expect(calls.filter((c) => c.key === "POST /relationships").at(-1)?.body).toEqual({ username: "tuna" });

    await user.click(tab(/Pending/)); // it now shows as an outgoing request
    expect(screen.getByText("Outgoing friend request")).toBeTruthy();
  });

  it("blocks and unblocks from the friends list", async () => {
    routes["PUT /relationships/u2/block"] = () => ({ data: { user: OTHER, kind: "blocked" } });
    routes["DELETE /relationships/u2"] = () => ({ data: null });
    const { user } = await signIn({ rels: [{ user: OTHER, kind: "friend" }] });
    await user.click(await screen.findByRole("button", { name: "Block Tuna" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Block Tuna" })).toBeNull());
    await user.click(tab("Blocked"));
    await user.click(screen.getByRole("button", { name: "Unblock Tuna" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Unblock Tuna" })).toBeNull());
    expect(calls.some((c) => c.key === "DELETE /relationships/u2")).toBe(true);
  });

  it("shows why a request was refused instead of failing silently", async () => {
    routes["DELETE /relationships/u2"] = () => ({ status: 400, errors: ["nope"] });
    const { user } = await signIn({ rels: [{ user: OTHER, kind: "friend" }] });
    await user.click(await screen.findByRole("button", { name: "Remove Tuna" }));
    expect(await screen.findByText("nope")).toBeTruthy();
    expect(screen.getByText("Tuna")).toBeTruthy(); // still listed
  });
});

describe("direct messages", () => {
  it("opens a conversation from the friends list, loads history, and sends", async () => {
    routes["POST /dms"] = (b) => ({ data: { ...dm("d1"), user: b.user_id === "u2" ? OTHER : THIRD } });
    routes["GET /channels/d1/messages"] = () => ({ data: { items: [mk("m2", "u2", "how's the water", 2), mk("m1", "u2", "hello there", 1)], pagination: { page_size: 50, has_more: false } } });
    for (const id of ["m1", "m2", "m3"]) routes[`POST /channels/d1/messages/${id}/ack`] = () => ({ data: null });
    let posted: { content: string; snowflake_id: string } | undefined;
    routes["POST /channels/d1/messages"] = (b) => { posted = b; return { data: mk("m3", "u1", b.content, 3, "d1", { snowflake_id: b.snowflake_id }) }; };
    const { user } = await signIn({ rels: [{ user: OTHER, kind: "friend" }] });

    await user.click(await screen.findByRole("button", { name: "Message Tuna" }));
    expect(calls.find((c) => c.key === "POST /dms")?.body).toEqual({ user_id: "u2" });
    expect(await screen.findByRole("heading", { name: "Tuna" })).toBeTruthy();
    expect(await screen.findByText("hello there")).toBeTruthy();
    expect(document.querySelector('[data-part="dm-item"][data-selected="true"]')).toBeTruthy(); // listed in the sidebar

    await user.type(screen.getByRole("textbox", { name: "Message @Tuna" }), "good morning{Enter}");
    expect(await screen.findByText("good morning")).toBeTruthy();
    expect(posted?.content).toBe("good morning");
    expect(posted?.snowflake_id).toMatch(/^[0-9a-f-]{36}$/);
  });

  it("badges unread conversations, counts live messages, and clears when you read them", async () => {
    routes["GET /channels/d1/messages"] = () => ({ data: { items: [mk("m6", "u2", "you there?", 6), mk("m5", "u2", "hey", 5)], pagination: { page_size: 50, has_more: false } } });
    routes["POST /channels/d1/messages/m6/ack"] = () => ({ data: null });
    routes["POST /channels/d1/messages/m7/ack"] = () => ({ data: null });
    const { user, ws } = await signIn({ dms: [dm("d1", "m5")], readStates: [{ channel_id: "d1", last_read_message_id: "m4", mention_count: 2 }] });

    expect(await screen.findByLabelText("2 unread")).toBeTruthy(); // on the conversation...
    expect(screen.getByLabelText("2 unread direct messages")).toBeTruthy(); // ...and on the Home button

    ws.says({ op: "dispatch", t: "MESSAGE_CREATE", d: mk("m6", "u2", "you there?", 6) }); // arrives while you're elsewhere
    expect(await screen.findByLabelText("3 unread")).toBeTruthy();

    await user.click(document.querySelector('[data-part="dm-item"]') as HTMLElement);
    expect(await screen.findByText("you there?")).toBeTruthy();
    await waitFor(() => expect(screen.queryByLabelText(/unread/)).toBeNull()); // read: badges gone

    // a message that arrives while the conversation is open doesn't badge
    ws.says({ op: "dispatch", t: "MESSAGE_CREATE", d: mk("m7", "u2", "hello?", 7) });
    expect(await screen.findByText("hello?")).toBeTruthy();
    await waitFor(() => expect(screen.queryByLabelText(/unread/)).toBeNull());
  });

  it("puts a brand-new conversation (created by the other person) in the list as it happens", async () => {
    const { ws } = await signIn();
    expect(screen.getByText(/No conversations yet/)).toBeTruthy();
    ws.says({ op: "dispatch", t: "DM_CHANNEL_CREATE", d: dm("d9") });
    await waitFor(() => expect(document.querySelectorAll('[data-part="dm-item"]')).toHaveLength(1));
    expect(screen.queryByText(/No conversations yet/)).toBeNull();
  });

  it("disables the box, with the reason, when you've blocked the other person", async () => {
    await (async () => {
      routes["GET /channels/d1/messages"] = () => ({ data: { items: [], pagination: { page_size: 50, has_more: false } } });
      const { user } = await signIn({ dms: [dm("d1")], rels: [{ user: OTHER, kind: "blocked" }] });
      await user.click(document.querySelector('[data-part="dm-item"]') as HTMLElement);
    })();
    const box = (await screen.findByPlaceholderText(/You blocked Tuna/)) as HTMLTextAreaElement;
    expect(box.disabled).toBe(true);
  });

  it("lets you start a conversation or a friendship from a member's card in a server", async () => {
    const chan = { topic: null, last_message_id: null, created_at: "2026-01-01T00:00:00Z" };
    const member = (u: typeof USER) => ({ id: u.id, username: u.username, display_name: u.display_name, nickname: null, avatar_key: null, is_bot: false, joined_at: "2026-01-01T00:00:00Z", role_ids: [] });
    routes["GET /servers/s1"] = () => ({
      data: {
        id: "s1", name: "The Aquarium", icon_key: null, created_at: "2026-01-01T00:00:00Z",
        roles: [{ id: "s1", name: "everyone", color: null, position: 0 }],
        channels: [
          { ...chan, id: "cat", name: "Text Channels", kind: "category", position: 0, parent_id: null },
          { ...chan, id: "c1", name: "general", kind: "text", position: 0, parent_id: "cat" },
        ],
        read_states: [], permissions: "3",
      },
    });
    routes["GET /servers/s1/members"] = () => ({ data: [member(USER), member(OTHER)] });
    routes["GET /channels/c1/messages"] = () => ({ data: { items: [], pagination: { page_size: 50, has_more: false } } });
    routes["GET /channels/d1/messages"] = () => ({ data: { items: [], pagination: { page_size: 50, has_more: false } } });
    routes["POST /relationships"] = () => ({ data: { user: OTHER, kind: "pending_out" } });
    routes["POST /dms"] = () => ({ data: dm("d1") });
    const { user } = await signIn();

    await user.click(await screen.findByRole("button", { name: "The Aquarium" }));
    const members = await screen.findByRole("complementary", { name: "Members" });
    await user.click(within(members).getByText("Tuna"));
    expect(await screen.findByText("@tuna")).toBeTruthy(); // the card

    await user.click(screen.getByRole("button", { name: "Add friend" }));
    expect(await screen.findByText("Friend request sent")).toBeTruthy();
    expect(calls.find((c) => c.key === "POST /relationships")?.body).toEqual({ username: "tuna" });

    await user.click(screen.getByRole("button", { name: "Send message" }));
    expect(await screen.findByRole("textbox", { name: "Message @Tuna" })).toBeTruthy(); // jumped to Home, into the conversation
    expect(screen.queryByRole("complementary", { name: "Members" })).toBeNull();
  });
});
