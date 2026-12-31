import { describe, expect, it } from "vitest";
import type { MessageDto, RoleDto } from "@/api/types";
import { tokenize } from "./content";
import { formatMessageTime } from "./format";
import { displayName, memberColor } from "./members";
import { applyReaction, mergeNewest, mergeUpdate, prependOlder, toRows, upsert, type LocalMessage } from "./messages";
import { Perm, hasPerm, parsePerms } from "./perms";

const U1 = "11111111-1111-1111-1111-111111111111";
const R1 = "22222222-2222-2222-2222-222222222222";

// ids sort like UUIDv7 (by time) so we can fake them with zero-padded numbers
const msg = (n: number, extra: Partial<LocalMessage> = {}): LocalMessage => ({
  id: String(n).padStart(4, "0"),
  channel_id: "c1",
  author_id: "a",
  content: `m${n}`,
  reply_to_id: null,
  pinned: false,
  edited_at: null,
  created_at: new Date(Date.UTC(2026, 11, 27, 12, n)).toISOString(),
  attachments: [],
  ...extra,
}) as MessageDto;

describe("perms", () => {
  it("parses decimal strings bigger than 2^53", () => {
    expect(parsePerms("4611686018427387904")).toBe(BigInt(1) << BigInt(62));
    expect(parsePerms("nonsense")).toBe(BigInt(0));
    expect(parsePerms(null)).toBe(BigInt(0));
  });
  it("checks bits, and administrators can do everything", () => {
    const sendOnly = Perm.SEND_MESSAGES;
    expect(hasPerm(sendOnly, Perm.SEND_MESSAGES)).toBe(true);
    expect(hasPerm(sendOnly, Perm.MANAGE_SERVER)).toBe(false);
    expect(hasPerm(Perm.ADMINISTRATOR, Perm.MANAGE_SERVER)).toBe(true);
  });
});

describe("members", () => {
  it("prefers nickname, then display name, then username", () => {
    expect(displayName({ nickname: "Nick", display_name: "Disp", username: "user" })).toBe("Nick");
    expect(displayName({ nickname: null, display_name: "Disp", username: "user" })).toBe("Disp");
    expect(displayName({ nickname: null, display_name: null, username: "user" })).toBe("user");
  });
  it("colors a name by the highest role that has a color", () => {
    const roles: RoleDto[] = [
      { id: "low", name: "low", color: 0xff0000, position: 1 },
      { id: "high", name: "high", color: 0x00ff00, position: 5 },
      { id: "plain", name: "plain", color: null, position: 9 },
    ];
    expect(memberColor({ role_ids: ["low", "high", "plain"] }, roles)).toBe("#00ff00");
    expect(memberColor({ role_ids: ["plain"] }, roles)).toBeUndefined();
    expect(memberColor({ role_ids: [] }, roles)).toBeUndefined();
  });
  it("pads short colors", () => {
    expect(memberColor({ role_ids: ["b"] }, [{ id: "b", name: "b", color: 0x0000ff, position: 1 }])).toBe("#0000ff");
  });
});

describe("tokenize", () => {
  it("finds user, role and everyone mentions", () => {
    expect(tokenize(`hi <@${U1}> and <@&${R1}> @everyone!`)).toEqual([
      { type: "text", value: "hi " },
      { type: "user", id: U1 },
      { type: "text", value: " and " },
      { type: "role", id: R1 },
      { type: "text", value: " " },
      { type: "everyone" },
      { type: "text", value: "!" },
    ]);
  });
  it("makes links but leaves trailing punctuation in the sentence", () => {
    expect(tokenize("see https://example.com/a?b=1, ok")).toEqual([
      { type: "text", value: "see " },
      { type: "link", url: "https://example.com/a?b=1" },
      { type: "text", value: "," },
      { type: "text", value: " ok" },
    ]);
    expect(tokenize("(https://example.com)")).toContainEqual({ type: "link", url: "https://example.com" });
  });
  it("leaves malformed mentions as plain text", () => {
    expect(tokenize("<@not-an-id>")).toEqual([{ type: "text", value: "<@not-an-id>" }]);
  });
});

describe("formatMessageTime", () => {
  const now = new Date(2026, 11, 29, 15, 0);
  it("says Today / Yesterday / a date", () => {
    expect(formatMessageTime(new Date(2026, 11, 29, 8, 5).toISOString(), now)).toBe("Today at 08:05");
    expect(formatMessageTime(new Date(2026, 11, 28, 22, 16).toISOString(), now)).toBe("Yesterday at 22:16");
    expect(formatMessageTime(new Date(2026, 11, 20, 9, 0).toISOString(), now)).toBe("12/20/2026");
  });
});

describe("message list helpers", () => {
  it("upsert replaces a pending message with the confirmed one that shares its snowflake", () => {
    const pending = msg(0, { id: "nonce-1", snowflake_id: "nonce-1", pending: true });
    const confirmed = msg(5, { snowflake_id: "nonce-1" });
    const out = upsert([msg(1), pending], confirmed);
    expect(out.map((m) => m.id)).toEqual(["0001", "0005"]);
    expect(out.some((m) => m.pending)).toBe(false);
  });
  it("upsert keeps pending messages last and replaces an edited one in place", () => {
    const out = upsert([msg(1), msg(2), msg(3, { pending: true, snowflake_id: "n" })], msg(2, { content: "edited" }));
    expect(out.map((m) => m.content)).toEqual(["m1", "edited", "m3"]);
  });
  it("prependOlder skips duplicates", () => {
    const out = prependOlder([msg(3), msg(4)], [msg(1), msg(2), msg(3)]);
    expect(out.map((m) => m.id)).toEqual(["0001", "0002", "0003", "0004"]);
  });
  it("mergeNewest drops messages deleted while offline, keeps older history and unsent messages", () => {
    const existing = [msg(1), msg(2), msg(3), msg(4, { pending: true, snowflake_id: "n" }), msg(5, { failed: true, snowflake_id: "f" })];
    const fetched = [msg(2), msg(3, { content: "changed" })]; // 3 survived, 2 survived; nothing else in range
    const out = mergeNewest(existing, fetched);
    expect(out.map((m) => m.id)).toEqual(["0001", "0002", "0003", "0004", "0005"]);
    expect(out.find((m) => m.id === "0003")?.content).toBe("changed");
  });
  it("a failed message stays at the bottom, whatever random id it was given", () => {
    const failed = msg(0, { id: "zzzz-random-v4", snowflake_id: "zzzz-random-v4", failed: true, created_at: new Date(Date.UTC(2026, 11, 27, 13, 0)).toISOString() });
    const out = upsert([msg(1), msg(2), failed], msg(3));
    expect(out.map((m) => m.id)).toEqual(["0001", "0002", "0003", "zzzz-random-v4"]);
    const early = { ...failed, id: "0000-random" };
    expect(upsert([msg(1), msg(2), early], msg(3)).map((m) => m.id)).toEqual(["0001", "0002", "0003", "0000-random"]);
  });
  it("mergeNewest removes a message the server no longer has", () => {
    const out = mergeNewest([msg(1), msg(2), msg(3)], [msg(1), msg(3)]);
    expect(out.map((m) => m.id)).toEqual(["0001", "0003"]);
  });
  it("mergeNewest drops a pending copy once the server returns it", () => {
    const pending = msg(0, { id: "n1", snowflake_id: "n1", pending: true });
    const out = mergeNewest([pending], [msg(7, { snowflake_id: "n1" })]);
    expect(out).toHaveLength(1);
    expect(out[0].pending).toBeFalsy();
  });
});

describe("toRows", () => {
  it("collapses a run by one author, and breaks on author, long gaps and new days", () => {
    const items = [
      msg(1),
      msg(2), // same author, 1 min later: collapsed
      msg(3, { author_id: "b" }), // different author: new header
      msg(20, { author_id: "b" }), // same author but 17 min later: new header
      msg(21, { author_id: "b", created_at: new Date(Date.UTC(2026, 11, 29, 12, 0)).toISOString() }), // days later: new header + divider
    ];
    const rows = toRows(items);
    expect(rows.map((r) => r.showHeader)).toEqual([true, false, true, true, true]);
    expect(rows[0].dayLabel).toBeNull();
    expect(rows[4].dayLabel).toMatch(/2026/);
  });
  it("a reply always gets its own header", () => {
    const rows = toRows([msg(1), msg(2, { reply_to_id: "0001" })]);
    expect(rows[1].showHeader).toBe(true);
  });
});

describe("reactions", () => {
  it("adds, counts, and tracks whether the reaction is mine", () => {
    let r = applyReaction(undefined, "👍", true, false);
    expect(r).toEqual([{ emoji: "👍", count: 1, me: false }]);
    r = applyReaction(r, "👍", true, true);
    expect(r).toEqual([{ emoji: "👍", count: 2, me: true }]);
    r = applyReaction(r, "🔥", true, false);
    expect(r.map((x) => x.emoji)).toEqual(["👍", "🔥"]);
  });
  it("removing someone else's keeps mine; removing the last one drops the chip", () => {
    let r = [{ emoji: "👍", count: 2, me: true }];
    r = applyReaction(r, "👍", false, false);
    expect(r).toEqual([{ emoji: "👍", count: 1, me: true }]);
    r = applyReaction(r, "👍", false, true);
    expect(r).toEqual([]);
  });
  it("never mutates the list it was given, and ignores removing something that isn't there", () => {
    const before = [{ emoji: "👍", count: 1, me: false }];
    applyReaction(before, "👍", true, true);
    expect(before).toEqual([{ emoji: "👍", count: 1, me: false }]);
    expect(applyReaction(before, "🔥", false, false)).toEqual(before);
  });
});

describe("mergeUpdate", () => {
  it("keeps my reactions highlighted when an update event (which can't know) says me=false", () => {
    const old = msg(1, { reactions: [{ emoji: "👍", count: 1, me: true }, { emoji: "🔥", count: 1, me: false }] });
    const update = msg(1, { content: "edited", reactions: [{ emoji: "👍", count: 2, me: false }, { emoji: "🔥", count: 1, me: false }] });
    const out = mergeUpdate(old, update);
    expect(out.content).toBe("edited");
    expect(out.reactions).toEqual([{ emoji: "👍", count: 2, me: true }, { emoji: "🔥", count: 1, me: false }]);
  });
  it("keeps the snowflake id so the row's React key doesn't change", () => {
    const out = mergeUpdate(msg(1, { snowflake_id: "n1" }), msg(1, { snowflake_id: null }));
    expect(out.snowflake_id).toBe("n1");
  });
  it("is what upsert uses when replacing an existing message", () => {
    const out = upsert([msg(1, { reactions: [{ emoji: "👍", count: 1, me: true }] })], msg(1, { reactions: [{ emoji: "👍", count: 1, me: false }] }));
    expect(out[0].reactions?.[0].me).toBe(true);
  });
});
