import { describe, expect, it } from "vitest";
import type { BlameHunk, BlameResult } from "#lib/api/history.ts";
import { buildBlameRows } from "./blame";

const hunk = (sha: string, startLine: number, lineCount: number): BlameHunk => ({
  sha,
  shortSha: sha.slice(0, 7),
  summary: sha,
  authorName: "A",
  authorTime: 0,
  startLine,
  lineCount,
  boundary: false,
});

const blame = (lines: string[], hunks: BlameHunk[]): BlameResult => ({
  sha: "h",
  path: "a.ts",
  lines,
  hunks,
  isBinary: false,
  tooLarge: false,
});

describe("buildBlameRows", () => {
  it("expands hunks into numbered rows and marks the first line of each", () => {
    const rows = buildBlameRows(
      blame(["a", "b", "c", "d"], [hunk("c1", 1, 1), hunk("c2", 2, 2), hunk("c1", 4, 1)]),
    );
    expect(rows.map((r) => [r.no, r.text, r.hunkIndex, r.first])).toEqual([
      [1, "a", 0, true],
      [2, "b", 1, true],
      [3, "c", 1, false],
      [4, "d", 2, true],
    ]);
    // Adjacent hunks alternate even when the same commit owns both.
    expect(rows[0].hunkIndex % 2).not.toBe(rows[1].hunkIndex % 2);
    expect(rows[2].hunkIndex % 2).not.toBe(rows[3].hunkIndex % 2);
  });

  it("tolerates missing lines and empty results", () => {
    expect(buildBlameRows(blame([], [hunk("c1", 1, 2)])).map((r) => r.text)).toEqual(["", ""]);
    expect(buildBlameRows(blame([], []))).toEqual([]);
  });

  it("handles ten thousand lines", () => {
    const lines = Array.from({ length: 10_000 }, (_, i) => `l${i}`);
    const hunks = Array.from({ length: 1000 }, (_, i) => hunk(`c${i}`, i * 10 + 1, 10));
    const rows = buildBlameRows(blame(lines, hunks));
    expect(rows).toHaveLength(10_000);
    expect(rows[9999].text).toBe("l9999");
  });
});
