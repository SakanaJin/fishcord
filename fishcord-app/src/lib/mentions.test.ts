import { describe, expect, it } from "vitest";
import { applyMentions, filterMentionables, findMentionQuery, mentionToken, tokensToLabels, type Mentionable } from "./mentions";

const U1 = "11111111-1111-1111-1111-111111111111";
const U2 = "22222222-2222-2222-2222-222222222222";
const R1 = "33333333-3333-3333-3333-333333333333";

const people: Mentionable[] = [
  { kind: "user", id: U1, label: "Sakana", sublabel: "sakana" },
  { kind: "user", id: U2, label: "Tuna", sublabel: "tuna_the_great" },
  { kind: "role", id: R1, label: "Mods" },
  { kind: "everyone", id: "everyone", label: "everyone" },
];

describe("findMentionQuery", () => {
  it("finds the @word the caret is inside", () => {
    expect(findMentionQuery("hi @tu", 6)).toEqual({ start: 3, query: "tu" });
    expect(findMentionQuery("@", 1)).toEqual({ start: 0, query: "" });
    expect(findMentionQuery("@tu and more", 3)).toEqual({ start: 0, query: "tu" }); // caret in the middle of the text
  });
  it("ignores an @ that is part of a word, or a word the caret has left", () => {
    expect(findMentionQuery("mail me@example", 15)).toBeNull();
    expect(findMentionQuery("hi @tuna and", 12)).toBeNull();
    expect(findMentionQuery("no mention", 10)).toBeNull();
  });
});

describe("filterMentionables", () => {
  it("ranks names that start with the query above ones that merely contain it", () => {
    const list: Mentionable[] = [
      { kind: "user", id: "a", label: "Fishcord Bot", sublabel: "bot" },
      { kind: "user", id: "b", label: "Bob", sublabel: "bob" },
      { kind: "user", id: "c", label: "Fisher", sublabel: "fisher" },
    ];
    expect(filterMentionables(list, "fish").map((m) => m.id)).toEqual(["a", "c"]);
    expect(filterMentionables(list, "b").map((m) => m.id)).toEqual(["b", "a"]); // Bob starts with b; Fishcord Bot contains it
  });
  it("matches the username too, case-insensitively, and caps the list", () => {
    expect(filterMentionables(people, "THE").map((m) => m.label)).toEqual(["Tuna"]); // tuna_the_great
    const many = Array.from({ length: 20 }, (_, i) => ({ kind: "user" as const, id: String(i), label: `user${i}` }));
    expect(filterMentionables(many, "", 8)).toHaveLength(8);
  });
});

describe("applyMentions / tokensToLabels", () => {
  const map = new Map([["@Tuna", `<@${U2}>`], ["@Tuna Fish", `<@${U1}>`], ["@everyone", "@everyone"]]);

  it("swaps picked labels for tokens, longest label first", () => {
    expect(applyMentions("hi @Tuna Fish and @Tuna!", map)).toBe(`hi <@${U1}> and <@${U2}>!`);
  });
  it("does not touch a label that is only the start of a longer word", () => {
    expect(applyMentions("@Tunafish is not @Tuna", map)).toBe(`@Tunafish is not <@${U2}>`);
  });
  it("does not touch an @ in the middle of a word", () => {
    expect(applyMentions("mail me@Tuna", map)).toBe("mail me@Tuna");
  });
  it("never rescans a token it just inserted", () => {
    // label "@1" must not match inside the freshly inserted "<@1111...>"
    const m = new Map([["@1", `<@${U1}>`]]);
    expect(applyMentions("ping @1", m)).toBe(`ping <@${U1}>`);
  });
  it("treats special characters in names literally", () => {
    const m = new Map([["@a.b (c)", `<@${U1}>`]]);
    expect(applyMentions("x @a.b (c) y", m)).toBe(`x <@${U1}> y`);
    expect(applyMentions("x @aXb (c) y", m)).toBe("x @aXb (c) y");
  });
  it("round-trips through editing", () => {
    const content = `hey <@${U1}> and <@&${R1}>, also <@${"9".repeat(8)}-9999-9999-9999-${"9".repeat(12)}>`;
    const names: Record<string, string> = { [U1]: "Sakana", [R1]: "Mods" };
    const { text, map: m } = tokensToLabels(content, (_k, id) => names[id]);
    expect(text).toBe(`hey @Sakana and @Mods, also <@${"9".repeat(8)}-9999-9999-9999-${"9".repeat(12)}>`); // unknown person stays raw
    expect(applyMentions(text, m)).toBe(content);
  });
  it("keeps the raw token when two people share a name", () => {
    const { text } = tokensToLabels(`<@${U1}> <@${U2}>`, () => "Same");
    expect(text).toBe(`@Same <@${U2}>`);
  });
});

describe("mentionToken", () => {
  it("builds the three token shapes the server understands", () => {
    expect(mentionToken(people[0])).toBe(`<@${U1}>`);
    expect(mentionToken(people[2])).toBe(`<@&${R1}>`);
    expect(mentionToken(people[3])).toBe("@everyone");
  });
});
