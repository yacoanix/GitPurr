import { describe, expect, it } from "vitest";
import { fuzzyMatch, highlightRuns, rankFiles } from "./fuzzy";

const paths = [
  "src/lib/components/diff/HistoryView.svelte",
  "src/lib/stores/history.svelte.ts",
  "src-tauri/src/git/history.rs",
  "README.md",
  "docs/history-notes.md",
  "src/lib/api/history.ts",
];

describe("fuzzyMatch", () => {
  it("matches a subsequence case-insensitively and reports positions", () => {
    const m = fuzzyMatch("src/Main.rs", "smr");
    expect(m?.positions).toEqual([0, 4, 9]);
  });

  it("rejects paths that lack the characters in order", () => {
    expect(fuzzyMatch("abc", "acb")).toBeNull();
    expect(fuzzyMatch("abc", "d")).toBeNull();
  });

  it("ignores whitespace in the query and matches everything when empty", () => {
    expect(fuzzyMatch("a/b.ts", "a b")?.positions).toEqual([0, 2]);
    expect(fuzzyMatch("a/b.ts", "  ")).toEqual({ path: "a/b.ts", score: 0, positions: [] });
  });

  it("tightens the match to the closest characters", () => {
    // Greedy matching would pick the first "a" and the last "b"; the tight one is "ab".
    expect(fuzzyMatch("a_xxx_ab", "ab")?.positions).toEqual([6, 7]);
  });
});

describe("rankFiles", () => {
  it("puts an exact file name first", () => {
    const ranked = rankFiles(paths, "readme.md", 10);
    expect(ranked[0].path).toBe("README.md");
  });

  it("prefers matches in the file name over matches in directories", () => {
    const ranked = rankFiles(["src/history/utils.ts", "src/utils/history.ts"], "history", 10);
    expect(ranked.map((m) => m.path)).toEqual(["src/utils/history.ts", "src/history/utils.ts"]);
  });

  it("breaks ties with the shorter path", () => {
    const ranked = rankFiles(["a/b/c/file.ts", "file.ts"], "file", 10).map((m) => m.path);
    expect(ranked).toEqual(["file.ts", "a/b/c/file.ts"]);
  });

  it("respects the limit and returns plain paths for an empty query", () => {
    expect(rankFiles(paths, "", 2).map((m) => m.path)).toEqual(paths.slice(0, 2));
    expect(rankFiles(paths, "s", 3)).toHaveLength(3);
  });

  it("returns nothing when no path matches", () => {
    expect(rankFiles(paths, "zzzz", 10)).toEqual([]);
  });

  it("stays fast on a large repository", () => {
    const big = Array.from({ length: 80_000 }, (_, i) => `pkg${i % 200}/module${i}/file${i}.ts`);
    const start = performance.now();
    const ranked = rankFiles(big, "m12f12", 200);
    expect(ranked.length).toBeGreaterThan(0);
    expect(performance.now() - start).toBeLessThan(1500);
  });
});

describe("highlightRuns", () => {
  it("alternates plain and matched runs", () => {
    expect(highlightRuns("abcd", [1, 2])).toEqual([
      { text: "a", hit: false },
      { text: "bc", hit: true },
      { text: "d", hit: false },
    ]);
  });

  it("returns a single run without positions", () => {
    expect(highlightRuns("abc", [])).toEqual([{ text: "abc", hit: false }]);
    expect(highlightRuns("", [])).toEqual([]);
  });
});
