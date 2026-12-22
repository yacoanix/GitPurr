import { describe, expect, it } from "vitest";
import type { DiffLine, Hunk } from "#lib/api/diff.ts";
import { fileRows, pairLines, splitRows, unifiedRows } from "./rows";

const l = (kind: DiffLine["kind"], content: string): DiffLine => ({
  kind,
  oldNo: null,
  newNo: null,
  content,
});

describe("pairLines", () => {
  it("shows context on both sides", () => {
    const c = l("context", "x");
    expect(pairLines([c])).toEqual([{ kind: "pair", left: c, right: c }]);
  });

  it("pairs deletions with additions index by index", () => {
    const [d1, d2, a1, a2] = [l("del", "1"), l("del", "2"), l("add", "A"), l("add", "B")];
    expect(pairLines([d1, d2, a1, a2])).toEqual([
      { kind: "pair", left: d1, right: a1 },
      { kind: "pair", left: d2, right: a2 },
    ]);
  });

  it("leaves leftovers unpaired", () => {
    const [d1, d2, a1] = [l("del", "1"), l("del", "2"), l("add", "A")];
    expect(pairLines([d1, d2, a1])).toEqual([
      { kind: "pair", left: d1, right: a1 },
      { kind: "pair", left: d2, right: null },
    ]);
    const [x1, x2, y1] = [l("add", "1"), l("add", "2"), l("context", "c")];
    expect(pairLines([x1, x2, y1])).toEqual([
      { kind: "pair", left: null, right: x1 },
      { kind: "pair", left: null, right: x2 },
      { kind: "pair", left: y1, right: y1 },
    ]);
  });

  it("keeps meta lines as full rows", () => {
    const m = l("meta", "\\ No newline at end of file");
    expect(pairLines([l("del", "a"), m])[1]).toEqual({ kind: "meta", line: m });
  });
});

describe("hunk rows", () => {
  const hunk = (lines: DiffLine[]): Hunk => ({
    header: "@@ -1 +1 @@",
    oldStart: 1,
    oldLines: 1,
    newStart: 1,
    newLines: 1,
    lines,
  });

  it("prefixes every hunk with a separator row", () => {
    const hunks = [hunk([l("add", "a")]), hunk([l("del", "b")])];
    const u = unifiedRows(hunks);
    expect(u.map((r) => r.kind)).toEqual(["hunk", "line", "hunk", "line"]);
    const s = splitRows(hunks);
    expect(s.map((r) => r.kind)).toEqual(["hunk", "pair", "hunk", "pair"]);
  });
});

describe("fileRows", () => {
  const first: Hunk = {
    header: "@@ -1,3 +1,3 @@",
    oldStart: 1,
    oldLines: 3,
    newStart: 1,
    newLines: 3,
    lines: [
      l("context", "a"),
      l("del", "b"),
      l("add", "B"),
      l("meta", "\\ No newline at end of file"),
      l("context", "c"),
    ],
  };
  const second: Hunk = { ...first, lines: [l("add", "z")] };
  const text = (side: "after" | "before" | "both", hunks = [first, second]): string[] =>
    fileRows(hunks, side).map((r) => r.content);

  it("shows the file after the change", () => {
    expect(text("after")).toEqual(["a", "B", "c", "z"]);
  });

  it("shows the file before the change", () => {
    expect(text("before")).toEqual(["a", "b", "c"]);
  });

  it("keeps removed lines inline in both mode and drops meta lines", () => {
    expect(text("both", [first])).toEqual(["a", "b", "B", "c"]);
  });
});
