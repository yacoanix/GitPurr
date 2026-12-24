import { describe, expect, it } from "vitest";
import { fuzzyMatch, segments } from "./fuzzy";

const score = (query: string, text: string) => fuzzyMatch(query, text)?.score ?? -Infinity;
const marked = (query: string, text: string) =>
  segments(text, fuzzyMatch(query, text)?.indices ?? [])
    .filter((s) => s.match)
    .map((s) => s.text);

describe("fuzzyMatch", () => {
  it("matches subsequences and rejects the rest", () => {
    expect(fuzzyMatch("fth", "Fetch")).not.toBeNull();
    expect(fuzzyMatch("hf", "Fetch")).toBeNull();
    expect(fuzzyMatch("fetchh", "Fetch")).toBeNull();
    expect(fuzzyMatch("  ", "Fetch")).toEqual({ score: 0, indices: [] });
  });

  it("ignores case and accents on both sides", () => {
    expect(marked("configuracion", "Configuración")).toEqual(["Configuración"]);
    expect(marked("RÁMA", "rama")).toEqual(["rama"]);
  });

  it("keeps offsets right with decomposed and astral characters", () => {
    expect(marked("bar", "cafe\u0301 bar")).toEqual(["bar"]);
    expect(marked("bar", "\u{1F600} bar")).toEqual(["bar"]);
  });

  it("ranks exact > prefix > word start > scattered", () => {
    const exact = score("push", "Push");
    const prefix = score("push", "Push and set upstream");
    const word = score("push", "Force push");
    const scattered = score("push", "Pull the stash");
    expect(exact).toBeGreaterThan(prefix);
    expect(prefix).toBeGreaterThan(word);
    expect(word).toBeGreaterThan(score("push", "xpushx"));
    expect(score("push", "xpushx")).toBeGreaterThan(scattered);
    expect(scattered).toBeGreaterThan(-Infinity);
  });

  it("finds the word start occurrence and highlights word initials", () => {
    expect(fuzzyMatch("log", "catalog/login")?.indices).toEqual([8, 9, 10]);
    expect(marked("fsb", "feature/side-bar")).toEqual(["f", "s", "b"]);
    expect(marked("gv", "GraphView")).toEqual(["G", "V"]);
  });

  it("prefers shorter texts within a tier", () => {
    expect(score("main", "main-2")).toBeGreaterThan(score("main", "main-release-candidate"));
  });
});
