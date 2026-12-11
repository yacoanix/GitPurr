import { describe, expect, it } from "vitest";
import { diffHunks, makeDiff, sourceFor } from "./diffs";
import { HUGE_TOTAL, hugeIndex, hugeRow, hugeSha } from "./huge";
import { computeLayout } from "./layout";
import { buildRepo } from "./repo";
import { MockWip } from "./wip";

describe("computeLayout", () => {
  it("matches the example of the backend documentation", () => {
    // M (parents A, B), A (parent R), B (parent R), R
    const { rows, maxColumns } = computeLayout([[1, 2], [3], [3], []]);
    expect(rows.map((r) => r.column)).toEqual([0, 0, 1, 0]);
    expect(rows[0].lines.map((l) => [l.from, l.to, l.isMerge])).toEqual([
      [0, 0, false],
      [0, 1, true],
    ]);
    expect(rows[1].lines.map((l) => [l.from, l.to])).toEqual([
      [0, 0],
      [1, 1],
    ]);
    expect(rows[2].lines.map((l) => [l.from, l.to])).toEqual([
      [0, 0],
      [1, 0],
    ]);
    expect(rows[3].lines).toEqual([]);
    expect(maxColumns).toBe(2);
  });
});

describe("buildRepo", () => {
  it("is deterministic and has branches, merges, tags and a stash", () => {
    const a = buildRepo({ path: "/x", name: "x", seed: 1, count: 300 });
    const b = buildRepo({ path: "/x", name: "x", seed: 1, count: 300 });
    expect(a.rows.map((r) => r.sha)).toEqual(b.rows.map((r) => r.sha));
    expect(a.rows.length).toBe(301);
    expect(a.rows.some((r) => r.isMerge)).toBe(true);
    expect(a.rows.some((r) => r.isStash)).toBe(true);
    expect(a.refs.tags.length).toBeGreaterThan(2);
    expect(a.refs.local.length).toBeGreaterThan(3);
    expect(a.meta.maxColumns).toBeGreaterThan(2);
  });

  it("builds a single lane history on request", () => {
    const repo = buildRepo({ path: "/y", name: "y", seed: 2, count: 30, linear: true });
    expect(repo.meta.maxColumns).toBe(1);
    expect(repo.rows.every((r) => r.graph.column === 0)).toBe(true);
  });
});

describe("huge fixture", () => {
  it("maps shas back to row indices", () => {
    for (const i of [0, 1, 4242, HUGE_TOTAL - 1]) expect(hugeIndex(hugeSha(i))).toBe(i);
    expect(hugeIndex("zzzzzzzz")).toBeNull();
  });

  it("generates rows on demand with parents on the following rows", () => {
    const row = hugeRow(150_004);
    expect(row.isMerge).toBe(true);
    expect(row.parents).toEqual([hugeSha(150_005), hugeSha(150_008)]);
  });
});

describe("diffs", () => {
  it("produces hunks with context and correct counters", () => {
    const before = Array.from({ length: 30 }, (_, i) => `line ${i}`);
    const after = before.slice();
    after[4] = "changed";
    after.splice(20, 0, "inserted");
    const hunks = diffHunks(before, after, 3);
    expect(hunks).toHaveLength(2);
    expect(hunks[0].header).toBe("@@ -2,7 +2,7 @@");
    expect(hunks[1].lines.filter((l) => l.kind === "add")).toHaveLength(1);
  });

  it("covers the whole file with a huge context", () => {
    const text = sourceFor("src/lib/stores/graph.svelte.ts");
    const diff = makeDiff("a.ts", null, "modified", text, sourceFor("a.ts"), 1_000_000);
    expect(diff.hunks).toHaveLength(1);
  });
});

describe("MockWip", () => {
  it("moves files between staged and unstaged", () => {
    const wip = new MockWip();
    const before = wip.status();
    expect(before.staged.length).toBeGreaterThan(0);
    expect(before.unstaged.length).toBeGreaterThan(0);
    const path = before.unstaged[0].path;
    wip.stage([path]);
    const after = wip.status();
    expect(after.unstaged.some((f) => f.path === path)).toBe(false);
    expect(after.staged.some((f) => f.path === path)).toBe(true);
  });

  it("can keep only the new untracked files", () => {
    const wip = new MockWip();
    wip.keepOnlyUntracked();
    const s = wip.status();
    expect(s.staged).toHaveLength(0);
    expect(s.unstaged.length).toBeGreaterThan(0);
    expect(s.unstaged.every((f) => f.status === "added")).toBe(true);
  });
});
