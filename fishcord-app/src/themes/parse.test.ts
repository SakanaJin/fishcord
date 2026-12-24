import { describe, expect, it } from "vitest";
import { parseThemeFile } from "./parse";

describe("parseThemeFile", () => {
  it("reads the header comment", () => {
    const t = parseThemeFile("nier.css", "/*\n * @name Nier Automata\n * @author sakana\n * @description Beige and brown.\n */\n:root{--background:#d1cdb7}");
    expect(t).toMatchObject({ id: "nier.css", name: "Nier Automata", author: "sakana", description: "Beige and brown." });
  });
  it("falls back to the file name", () => {
    expect(parseThemeFile("plain.css", ":root{}").name).toBe("plain");
    expect(parseThemeFile("x.css", "/* just a note */ :root{}").name).toBe("x");
  });
});
