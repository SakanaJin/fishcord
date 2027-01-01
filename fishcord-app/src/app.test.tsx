// @vitest-environment jsdom
// Renders the real <App/> against a fake backend + fake WebSocket and clicks through the flows.
import { StrictMode } from "react";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const USER = { id: "u1", username: "sakana", display_name: "Sakana", avatar_key: null, is_bot: false, created_at: "2026-01-01T00:00:00Z" };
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
let calls: { key: string; body: any; headers: Headers }[];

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
    calls.push({ key, body, headers });
    const r = routes[key]?.(body, headers) ?? { status: 404, errors: ["not found"] };
    const bad = (r.status ?? 200) >= 400 || !!r.errors?.length || !!r.form;
    return new Response(JSON.stringify({ has_errors: bad, errors: r.errors ?? [], form_errors: r.form ?? {}, data: r.data ?? null }), { status: r.status ?? 200 });
  });
});
afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

async function mount() {
  const { default: App } = await import("./App");
  render(<StrictMode><App /></StrictMode>); // StrictMode on purpose: dev runs effects twice
}
const connect = async () => {
  await waitFor(() => expect(FakeSocket.all.length).toBeGreaterThan(0));
  const ws = FakeSocket.all.at(-1)!;
  ws.says({ op: "hello", d: { heartbeat_interval_ms: 30000 } });
  return ws;
};

describe("app", () => {
  it("shows the login screen when there is no saved session", async () => {
    await mount();
    expect(await screen.findByLabelText("Email")).toBeTruthy();
    expect(calls).toHaveLength(0); // no token, so nothing to validate
  });

  it("logs in, stores the token, opens the gateway and shows the shell", async () => {
    routes["POST /auth/login"] = (b) => b.password === "hunter22" ? { data: { token: "tok123", user: USER } } : { status: 401, errors: ["Invalid email or password"] };
    const user = userEvent.setup();
    await mount();

    await user.type(await screen.findByLabelText("Email"), "me@x.com");
    await user.type(screen.getByLabelText("Password"), "hunter22");
    await user.click(screen.getByRole("button", { name: "Log in" }));

    expect(calls[0].key).toBe("POST /auth/login");
    expect(calls[0].body).toEqual({ email: "me@x.com", password: "hunter22" });
    expect(await screen.findByText("Sakana")).toBeTruthy();
    expect(localStorage.getItem("fishcord:secret:session-token:http://127.0.0.1:8000")).toBe("tok123");

    const ws = await connect();
    expect(ws.url).toBe("ws://127.0.0.1:8000/api/v1/gateway");
    expect(ws.sent).toEqual([{ op: "identify", token: "tok123" }]);
    ws.says({ op: "ready", d: READY });
    expect(await screen.findByText("Connected")).toBeTruthy();
    expect(screen.getByRole("button", { name: "The Aquarium" })).toBeTruthy();
  });

  it("shows the backend's error without leaving the login screen", async () => {
    routes["POST /auth/login"] = () => ({ status: 400, form: { password: ["Invalid email or password"] } });
    const user = userEvent.setup();
    await mount();
    await user.type(await screen.findByLabelText("Email"), "me@x.com");
    await user.type(screen.getByLabelText("Password"), "wrongwrong");
    await user.click(screen.getByRole("button", { name: "Log in" }));
    expect(await screen.findByText("Invalid email or password")).toBeTruthy();
    expect(screen.queryByText("Sakana")).toBeNull();
  });

  it("registers with the invite token and the right body", async () => {
    routes["POST /auth"] = () => ({ data: { token: "newtok", user: USER } });
    const user = userEvent.setup();
    await mount();
    await user.click(await screen.findByRole("tab", { name: "Register" }));
    await user.type(screen.getByLabelText("Invite token"), "letmein");
    await user.type(screen.getByLabelText("Email"), "me@x.com");
    await user.type(screen.getByLabelText("Username"), "sakana");
    await user.type(screen.getByLabelText("Password"), "hunter22hunter22");
    await user.type(screen.getByLabelText("Confirm password"), "hunter22hunter22");
    await user.click(screen.getByRole("button", { name: "Create account" }));
    expect(await screen.findByText("Sakana")).toBeTruthy();
    expect(calls[0].body).toEqual({ token: "letmein", email: "me@x.com", username: "sakana", display_name: undefined, password: "hunter22hunter22" });
  });

  it("blocks registration when the passwords don't match", async () => {
    const user = userEvent.setup();
    await mount();
    await user.click(await screen.findByRole("tab", { name: "Register" }));
    await user.type(screen.getByLabelText("Password"), "hunter22hunter22");
    await user.type(screen.getByLabelText("Confirm password"), "different");
    expect(screen.getByText("Passwords don't match.")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Create account" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("restores a saved session on launch (once, even under StrictMode)", async () => {
    localStorage.setItem("fishcord:secret:session-token:http://127.0.0.1:8000", "saved");
    routes["GET /auth/me"] = (_b, h) => h.get("Authorization") === "Bearer saved" ? { data: USER } : { status: 401, errors: ["unauthorized"] };
    await mount();
    expect(await screen.findByText("Sakana")).toBeTruthy();
    expect(calls.filter((c) => c.key === "GET /auth/me")).toHaveLength(1);
  });

  it("drops a saved token the server no longer accepts", async () => {
    localStorage.setItem("fishcord:secret:session-token:http://127.0.0.1:8000", "stale");
    routes["GET /auth/me"] = () => ({ status: 401, errors: ["unauthorized"] });
    await mount();
    expect(await screen.findByLabelText("Email")).toBeTruthy();
    expect(localStorage.getItem("fishcord:secret:session-token:http://127.0.0.1:8000")).toBeNull();
  });

  it("offers a retry when the server can't be reached on launch", async () => {
    localStorage.setItem("fishcord:secret:session-token:http://127.0.0.1:8000", "saved");
    vi.stubGlobal("fetch", async () => { throw new TypeError("fetch failed"); });
    await mount();
    expect(await screen.findByText("Can't reach the server.")).toBeTruthy();
    expect(localStorage.getItem("fishcord:secret:session-token:http://127.0.0.1:8000")).toBe("saved"); // not thrown away
  });

  it("logs out: revokes on the server, clears the token, closes the socket", async () => {
    routes["POST /auth/login"] = () => ({ data: { token: "tok", user: USER } });
    routes["POST /auth/logout"] = () => ({ data: null });
    const user = userEvent.setup();
    await mount();
    await user.type(await screen.findByLabelText("Email"), "me@x.com");
    await user.type(screen.getByLabelText("Password"), "hunter22");
    await user.click(screen.getByRole("button", { name: "Log in" }));
    await screen.findByText("Sakana");
    const ws = await connect(); ws.says({ op: "ready", d: READY });

    await user.click(screen.getByRole("button", { name: "Settings" }));
    await user.click(screen.getByRole("button", { name: "Log out" }));
    expect(await screen.findByLabelText("Email")).toBeTruthy();
    expect(calls.some((c) => c.key === "POST /auth/logout")).toBe(true);
    expect(localStorage.getItem("fishcord:secret:session-token:http://127.0.0.1:8000")).toBeNull();
    // and nothing reconnects
    const count = FakeSocket.all.length;
    await new Promise((r) => setTimeout(r, 50));
    expect(FakeSocket.all.length).toBe(count);
  });

  it("applies the color mode to <html>", async () => {
    await mount();
    await screen.findByLabelText("Email");
    expect(document.documentElement.dataset.theme).toBe("light");
  });

  it("opens a server, shows history, sends a message without duplicating it, and wipes chat state on logout", async () => {
    const OTHER = { ...USER, id: "u2", username: "tuna", display_name: "Tuna" };
    const member = (u: typeof USER) => ({ id: u.id, username: u.username, display_name: u.display_name, nickname: null, avatar_key: null, is_bot: false, joined_at: "2026-01-01T00:00:00Z", role_ids: [] });
    const mk = (id: string, author: string, content: string, minute: number, snowflake: string | null = null) => ({
      id, snowflake_id: snowflake, channel_id: "c1", author_id: author, content, reply_to_id: null, pinned: false,
      edited_at: null, created_at: `2026-12-27T12:0${minute}:00Z`, attachments: [],
    });
    const chan = { topic: null, last_message_id: null, created_at: "2026-01-01T00:00:00Z" };
    routes["POST /auth/login"] = () => ({ data: { token: "tok", user: USER } });
    routes["GET /servers/s1"] = () => ({
      data: {
        id: "s1", name: "The Aquarium", icon_key: null, created_at: "2026-01-01T00:00:00Z",
        roles: [{ id: "s1", name: "everyone", color: null, position: 0 }],
        channels: [
          { ...chan, id: "cat", name: "Text Channels", kind: "category", position: 0, parent_id: null },
          { ...chan, id: "c1", name: "general", kind: "text", position: 0, parent_id: "cat", topic: "fish talk" },
        ],
        read_states: [], permissions: "3", // VIEW_CHANNEL | SEND_MESSAGES
      },
    });
    routes["GET /servers/s1/members"] = () => ({ data: [member(USER), member(OTHER)] });
    routes["GET /channels/c1/messages"] = () => ({
      data: { items: [mk("m2", "u2", "how's the water", 2), { ...mk("m9", "u2", "from another channel", 5), channel_id: "c2" }, mk("m1", "u2", "hello there", 1)], pagination: { page_size: 50, has_more: false } },
    });
    let posted: { content: string; snowflake_id: string } | undefined;
    routes["POST /channels/c1/messages"] = (b) => { posted = b; return { data: mk("m3", "u1", b.content, 3, b.snowflake_id) }; };
    for (const id of ["m1", "m2", "m3"]) routes[`POST /channels/c1/messages/${id}/ack`] = () => ({ data: null });
    routes["POST /auth/logout"] = () => ({ data: null });

    const user = userEvent.setup();
    await mount();
    await user.type(await screen.findByLabelText("Email"), "me@x.com");
    await user.type(screen.getByLabelText("Password"), "hunter22");
    await user.click(screen.getByRole("button", { name: "Log in" }));
    await screen.findByText("Sakana");
    const ws = await connect();
    ws.says({ op: "ready", d: { ...READY, presences: [{ user_id: "u2", status: "online" }] } });

    // pick the server: channel, topic, history and members all load
    await user.click(await screen.findByRole("button", { name: "The Aquarium" }));
    expect(await screen.findByRole("heading", { name: "general" })).toBeTruthy();
    expect(screen.getByText("fish talk")).toBeTruthy();
    expect(await screen.findByText("hello there")).toBeTruthy();
    expect(screen.getByText("how's the water")).toBeTruthy();
    expect(screen.queryByText("from another channel")).toBeNull(); // belongs to a different channel
    // two messages in a row by one person share a single header
    expect(document.querySelectorAll('[data-part="message-author"]')).toHaveLength(1);
    expect(await screen.findByText(/Online — 1/)).toBeTruthy();
    expect(screen.getByText(/Offline — 1/)).toBeTruthy();

    // send
    const box = screen.getByRole("textbox", { name: "Message #general" }) as HTMLTextAreaElement;
    await user.type(box, "good morning{Enter}");
    expect(await screen.findByText("good morning")).toBeTruthy();
    expect(posted?.content).toBe("good morning");
    expect(posted?.snowflake_id).toMatch(/^[0-9a-f-]{36}$/);
    expect(box.value).toBe("");

    // the server also broadcasts our own message back over the socket: it must not appear twice
    ws.says({ op: "dispatch", t: "MESSAGE_CREATE", d: mk("m3", "u1", "good morning", 3, posted!.snowflake_id) });
    expect(screen.getAllByText("good morning")).toHaveLength(1);

    // someone else's message arrives live
    ws.says({ op: "dispatch", t: "MESSAGE_CREATE", d: mk("m4", "u2", "morning!", 4) });
    expect(await screen.findByText("morning!")).toBeTruthy();

    // logging out forgets it all
    await user.click(screen.getByRole("button", { name: "Settings" }));
    await user.click(screen.getByRole("button", { name: "Log out" }));
    await screen.findByLabelText("Email");
    const { useServers } = await import("./stores/servers");
    const { useMessages } = await import("./stores/messages");
    expect(useServers.getState().list).toEqual([]);
    expect(useMessages.getState().channels).toEqual({});
  });

describe("chat actions", () => {
  const CHAN = { topic: null, last_message_id: null, created_at: "2026-01-01T00:00:00Z" };
  const OTHER = { ...USER, id: "u2", username: "tuna", display_name: "Tuna" };
  const member = (u: typeof USER) => ({ id: u.id, username: u.username, display_name: u.display_name, nickname: null, avatar_key: null, is_bot: false, joined_at: "2026-01-01T00:00:00Z", role_ids: [] });
  const mk = (id: string, author: string, content: string, minute: number, extra: Record<string, unknown> = {}) => ({
    id, snowflake_id: null, channel_id: "c1", author_id: author, content, reply_to_id: null, pinned: false,
    edited_at: null, created_at: `2026-12-27T12:0${minute}:00Z`, attachments: [], reactions: [], ...extra,
  });

  /** Log in, open "The Aquarium" and #general. m1, m2 are Tuna's; m3 is yours. `perms` = your server permission bits. */
  async function openChat(perms: string) {
    routes["POST /auth/login"] = () => ({ data: { token: "tok", user: USER } });
    routes["GET /servers/s1"] = () => ({
      data: {
        id: "s1", name: "The Aquarium", icon_key: null, created_at: "2026-01-01T00:00:00Z",
        roles: [{ id: "s1", name: "everyone", color: null, position: 0 }],
        channels: [
          { ...CHAN, id: "cat", name: "Text Channels", kind: "category", position: 0, parent_id: null },
          { ...CHAN, id: "c1", name: "general", kind: "text", position: 0, parent_id: "cat" },
        ],
        read_states: [], permissions: perms,
      },
    });
    routes["GET /servers/s1/members"] = () => ({ data: [member(USER), member(OTHER)] });
    routes["GET /channels/c1/messages"] = () => ({
      data: { items: [mk("m3", "u1", "my own note", 3), mk("m2", "u2", "how's the water", 2), mk("m1", "u2", "hello there", 1)], pagination: { page_size: 50, has_more: false } },
    });
    for (const id of ["m1", "m2", "m3", "m4"]) routes[`POST /channels/c1/messages/${id}/ack`] = () => ({ data: null });
    const user = userEvent.setup();
    await mount();
    await user.type(await screen.findByLabelText("Email"), "me@x.com");
    await user.type(screen.getByLabelText("Password"), "hunter22");
    await user.click(screen.getByRole("button", { name: "Log in" }));
    await screen.findByText("Sakana");
    const ws = await connect();
    ws.says({ op: "ready", d: { ...READY, presences: [] } });
    await user.click(await screen.findByRole("button", { name: "The Aquarium" }));
    await screen.findByText("my own note");
    return { user, ws };
  }

  it("edits your own message in place, and only your own", async () => {
    routes["PUT /channels/c1/messages/m3"] = (b) => ({ data: mk("m3", "u1", b.content, 3, { edited_at: "2026-12-27T12:09:00Z" }) });
    const { user } = await openChat("3");
    expect(screen.getAllByRole("button", { name: "Edit message" })).toHaveLength(1); // not on Tuna's messages
    expect(screen.queryAllByRole("button", { name: "Add reaction" })).toHaveLength(0); // no ADD_REACTIONS bit

    await user.click(screen.getByRole("button", { name: "Edit message" }));
    const editor = screen.getByRole("textbox", { name: "Edit message" });
    expect((editor as HTMLTextAreaElement).value).toBe("my own note");
    await user.clear(editor);
    await user.type(editor, "fixed note{Enter}");

    expect(await screen.findByText("fixed note")).toBeTruthy();
    expect(screen.getByText("(edited)")).toBeTruthy();
    expect(calls.find((c) => c.key === "PUT /channels/c1/messages/m3")?.body).toEqual({ content: "fixed note" });
    expect(screen.queryByRole("textbox", { name: "Edit message" })).toBeNull(); // editor closed
  });

  it("Escape cancels an edit without calling the server", async () => {
    const { user } = await openChat("3");
    await user.click(screen.getByRole("button", { name: "Edit message" }));
    await user.type(screen.getByRole("textbox", { name: "Edit message" }), " nope{Escape}");
    expect(screen.queryByRole("textbox", { name: "Edit message" })).toBeNull();
    expect(screen.getByText("my own note")).toBeTruthy();
    expect(calls.some((c) => c.key.startsWith("PUT /channels"))).toBe(false);
  });

  it("shows the server's reason when an edit is rejected, and keeps the editor open", async () => {
    routes["PUT /channels/c1/messages/m3"] = () => ({ status: 403, errors: ["Missing permissions"] });
    const { user } = await openChat("3");
    await user.click(screen.getByRole("button", { name: "Edit message" }));
    await user.type(screen.getByRole("textbox", { name: "Edit message" }), "!{Enter}");
    expect(await screen.findByText("Missing permissions")).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Edit message" })).toBeTruthy();
  });

  it("deletes your own message after a confirmation; moderators also get the button on others' messages", async () => {
    routes["DELETE /channels/c1/messages/m3"] = () => ({ data: null });
    const { user } = await openChat("3");
    expect(screen.getAllByRole("button", { name: "Delete message" })).toHaveLength(1); // only your own without MANAGE_MESSAGES

    await user.click(screen.getByRole("button", { name: "Delete message" }));
    expect(await screen.findByText("Delete this message?")).toBeTruthy();
    expect(calls.some((c) => c.key === "DELETE /channels/c1/messages/m3")).toBe(false); // not yet
    await user.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(screen.queryByText("my own note")).toBeNull());
    expect(calls.some((c) => c.key === "DELETE /channels/c1/messages/m3")).toBe(true);
  });

  it("gives moderators (MANAGE_MESSAGES) a delete button on everyone's messages", async () => {
    await openChat(String(3 + 4)); // VIEW | SEND | MANAGE_MESSAGES
    expect(screen.getAllByRole("button", { name: "Delete message" })).toHaveLength(3);
    expect(screen.getAllByRole("button", { name: "Edit message" })).toHaveLength(1); // still only your own
  });

  it("reacts through the picker, follows live events, and keeps 'mine' through an update", async () => {
    routes["PUT /channels/c1/messages/m1/reactions/%F0%9F%91%8D"] = () => ({ data: null });
    routes["DELETE /channels/c1/messages/m1/reactions/%F0%9F%91%8D"] = () => ({ data: null });
    const { user, ws } = await openChat(String(3 + 8192)); // VIEW | SEND | ADD_REACTIONS
    const event = (t: string, who: string) => ws.says({ op: "dispatch", t, d: { channel_id: "c1", message_id: "m1", user_id: who, emoji: "👍" } });

    await user.click(screen.getAllByRole("button", { name: "Add reaction" })[0]); // the first message is m1
    await user.click(await screen.findByRole("button", { name: "React with 👍" }));
    expect(calls.some((c) => c.key === "PUT /channels/c1/messages/m1/reactions/%F0%9F%91%8D")).toBe(true);
    expect(screen.queryByRole("button", { name: "👍 1" })).toBeNull(); // nothing until the server's event arrives

    event("REACTION_ADD", "u1"); // the server tells everyone, including me
    let chip = await screen.findByRole("button", { name: "👍 1" });
    expect(chip.getAttribute("aria-pressed")).toBe("true");

    event("REACTION_ADD", "u2"); // Tuna joins in
    chip = await screen.findByRole("button", { name: "👍 2" });
    expect(chip.getAttribute("aria-pressed")).toBe("true");

    // an unrelated update to the message (it can't know which reactions are mine) must not un-highlight it
    ws.says({ op: "dispatch", t: "MESSAGE_UPDATE", d: mk("m1", "u2", "hello there", 1, { reactions: [{ emoji: "👍", count: 2, me: false }] }) });
    expect((await screen.findByRole("button", { name: "👍 2" })).getAttribute("aria-pressed")).toBe("true");

    await user.click(chip); // click your own reaction to take it back
    expect(calls.some((c) => c.key === "DELETE /channels/c1/messages/m1/reactions/%F0%9F%91%8D")).toBe(true);
    event("REACTION_REMOVE", "u1");
    chip = await screen.findByRole("button", { name: "👍 1" });
    expect(chip.getAttribute("aria-pressed")).toBe("false");
    event("REACTION_REMOVE", "u2");
    await waitFor(() => expect(screen.queryByRole("button", { name: /👍/ })).toBeNull());
  });

  it("explains why a reaction failed instead of silently doing nothing", async () => {
    routes["PUT /channels/c1/messages/m1/reactions/%F0%9F%91%8D"] = () => ({ status: 403, errors: ["Missing permissions"] });
    const { user } = await openChat(String(3 + 8192));
    await user.click(screen.getAllByRole("button", { name: "Add reaction" })[0]);
    await user.click(await screen.findByRole("button", { name: "React with 👍" }));
    expect(await screen.findByText(/Couldn't add reaction: Missing permissions/)).toBeTruthy();
  });

  it("uploads a picked file, sends the message with its id, and shows the attachment", async () => {
    const att = { id: "a1", filename: "note.pdf", content_type: "application/pdf", size_bytes: 2048, width: null, height: null, url: "/media/attachments/a1.pdf", thumbnail_url: null };
    routes["POST /channels/c1/attachments"] = () => ({ data: att });
    let posted: { content: string; snowflake_id: string; attachment_ids?: string[] } | undefined;
    routes["POST /channels/c1/messages"] = (b) => { posted = b; return { data: mk("m4", "u1", b.content, 4, { snowflake_id: b.snowflake_id, attachments: [att] }) }; };
    const { user } = await openChat(String(3 + 4096)); // VIEW | SEND | ATTACH_FILES

    await user.upload(screen.getByLabelText("Choose files"), new File(["hi"], "note.pdf", { type: "application/pdf" }));
    expect(await screen.findByText("note.pdf")).toBeTruthy(); // chip in the composer
    const upload = calls.find((c) => c.key === "POST /channels/c1/attachments")!;
    expect((upload.body as FormData).get("file")).toBeInstanceOf(File);
    expect(upload.headers.get("Content-Type")).toBeNull();
    await screen.findByText("1 KB"); // upload finished (the chip shows the picked file's size; 2 bytes rounds up to 1 KB)

    await user.type(screen.getByRole("textbox", { name: "Message #general" }), "see file{Enter}");
    await waitFor(() => expect(posted).toBeTruthy());
    expect(posted?.content).toBe("see file");
    expect(posted?.attachment_ids).toEqual(["a1"]);
    expect(await screen.findByText("see file")).toBeTruthy();
    expect(screen.getAllByText("note.pdf")).toHaveLength(1); // now in the message, gone from the composer
  });

  it("can send a file with no text, and refuses to send while an upload is still running", async () => {
    const att = { id: "a1", filename: "pic.png", content_type: "image/png", size_bytes: 10, width: 1, height: 1, url: "/media/attachments/a1.png", thumbnail_url: null };
    let finish!: () => void;
    const gate = new Promise<void>((r) => (finish = r));
    vi.stubGlobal("fetch", ((orig) => async (url: string, init: RequestInit) => {
      if (init.method === "POST" && url.endsWith("/channels/c1/attachments")) await gate; // hold the upload open
      return orig(url, init);
    })(globalThis.fetch as any));
    routes["POST /channels/c1/attachments"] = () => ({ data: att });
    routes["POST /channels/c1/messages"] = (b) => ({ data: mk("m4", "u1", b.content, 4, { snowflake_id: b.snowflake_id, attachments: [att] }) });
    const { user } = await openChat(String(3 + 4096));

    await user.upload(screen.getByLabelText("Choose files"), new File(["x"], "pic.png", { type: "image/png" }));
    expect(await screen.findByText("Uploading…")).toBeTruthy();
    await user.type(screen.getByRole("textbox", { name: "Message #general" }), "{Enter}");
    expect(calls.some((c) => c.key === "POST /channels/c1/messages")).toBe(false); // still uploading: Enter does nothing

    finish();
    await screen.findByText("1 KB"); // upload finished
    await user.type(screen.getByRole("textbox", { name: "Message #general" }), "{Enter}");
    await waitFor(() => expect(calls.some((c) => c.key === "POST /channels/c1/messages")).toBe(true));
    expect(calls.find((c) => c.key === "POST /channels/c1/messages")?.body).toMatchObject({ content: "", attachment_ids: ["a1"] });
  });

  it("rejects oversized files before uploading, and hides the attach button without ATTACH_FILES", async () => {
    const { user } = await openChat(String(3 + 4096));
    await user.upload(screen.getByLabelText("Choose files"), new File([new Uint8Array(26 * 1024 * 1024)], "big.pdf", { type: "application/pdf" }));
    expect(await screen.findByText(/too large/)).toBeTruthy();
    expect(calls.some((c) => c.key === "POST /channels/c1/attachments")).toBe(false);
  });

  it("has no attach button without the ATTACH_FILES permission", async () => {
    await openChat("3");
    expect(screen.queryByRole("button", { name: "Attach files" })).toBeNull();
    expect(screen.queryByLabelText("Choose files")).toBeNull();
  });

  it("offers people when you type @, inserts the name, and sends the id token", async () => {
    let posted: { content: string } | undefined;
    routes["POST /channels/c1/messages"] = (b) => { posted = b; return { data: mk("m4", "u1", b.content, 4, { snowflake_id: b.snowflake_id }) }; };
    const { user } = await openChat("3");
    const box = screen.getByRole("textbox", { name: "Message #general" }) as HTMLTextAreaElement;

    await user.type(box, "hi @tu");
    expect(await screen.findByRole("listbox", { name: "Mention suggestions" })).toBeTruthy();
    expect(screen.getByRole("option", { name: /Tuna/ })).toBeTruthy();
    expect(screen.queryByRole("option", { name: /Sakana/ })).toBeNull(); // doesn't match "tu"

    await user.keyboard("{Enter}"); // picks Tuna instead of sending
    expect(box.value).toBe("hi @Tuna ");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(calls.some((c) => c.key === "POST /channels/c1/messages")).toBe(false);

    await user.keyboard("look{Enter}");
    await waitFor(() => expect(posted).toBeTruthy());
    expect(posted?.content).toBe("hi <@u2> look"); // the readable name became the id token
  });

  it("moves through the list with the arrow keys and closes it with Escape", async () => {
    const { user } = await openChat("3");
    const box = screen.getByRole("textbox", { name: "Message #general" }) as HTMLTextAreaElement;
    await user.type(box, "@");
    const options = await screen.findAllByRole("option");
    expect(options).toHaveLength(2); // no @everyone without the permission
    expect(options[0].textContent).toContain("Sakana"); // sorted by name
    expect(options[1].textContent).toContain("Tuna");
    expect(options[0].getAttribute("aria-selected")).toBe("true");

    await user.keyboard("{ArrowDown}{Enter}");
    expect(box.value).toBe("@Tuna ");

    await user.clear(box);
    await user.type(box, "@");
    await screen.findByRole("listbox");
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
    await user.keyboard("s"); // still the same @word: stays closed
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(calls.some((c) => c.key === "POST /channels/c1/messages")).toBe(false);
  });

  it("only offers @everyone to people who may use it", async () => {
    let posted: { content: string } | undefined;
    routes["POST /channels/c1/messages"] = (b) => { posted = b; return { data: mk("m4", "u1", b.content, 4, { snowflake_id: b.snowflake_id }) }; };
    const { user } = await openChat(String(3 + 8)); // VIEW | SEND | MENTION_EVERYONE
    const box = screen.getByRole("textbox", { name: "Message #general" }) as HTMLTextAreaElement;
    await user.type(box, "@every");
    await user.keyboard("{Enter}");
    expect(box.value).toBe("@everyone ");
    await user.keyboard("dinner{Enter}");
    await waitFor(() => expect(posted).toBeTruthy());
    expect(posted?.content).toBe("@everyone dinner");
  });

  it("offers no @everyone without the permission", async () => {
    const { user } = await openChat("3");
    await user.type(screen.getByRole("textbox", { name: "Message #general" }), "@every");
    expect(screen.queryByRole("listbox")).toBeNull();
  });
});
});
