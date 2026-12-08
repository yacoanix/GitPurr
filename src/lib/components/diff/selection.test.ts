import { describe, expect, it } from "vitest";
import type { DiffLine, Hunk } from "$lib/api/diff";
import {
  EMPTY_SELECTION,
  buildLineIndex,
  clickLine,
  isLineSelected,
  reconcile,
  selectedIndices,
} from "./selection";

const l = (kind: DiffLine["kind"], content = ""): DiffLine => ({
  kind,
  oldNo: null,
  newNo: null,
  content,
});

const hunk = (lines: DiffLine[]): Hunk => ({
  header: "@@ -1 +1 @@",
  oldStart: 1,
  oldLines: 1,
  newStart: 1,
  newLines: 1,
  lines,
});

// hunk 0: ctx, -a, +b, +c, ctx, meta   hunk 1: -x, +y
const hunks = [
  hunk([l("context"), l("del"), l("add"), l("add"), l("context"), l("meta")]),
  hunk([l("del"), l("add")]),
];

describe("clickLine", () => {
  it("toggles a changed line", () => {
    let sel = clickLine(EMPTY_SELECTION, hunks, 0, 1, false);
    expect(selectedIndices(sel)).toEqual([1]);
    sel = clickLine(sel, hunks, 0, 3, false);
    expect(selectedIndices(sel)).toEqual([1, 3]);
    sel = clickLine(sel, hunks, 0, 1, false);
    expect(selectedIndices(sel)).toEqual([3]);
    sel = clickLine(sel, hunks, 0, 3, false);
    expect(sel).toBe(EMPTY_SELECTION);
  });

  it("ignores context and meta lines", () => {
    expect(clickLine(EMPTY_SELECTION, hunks, 0, 0, false)).toBe(EMPTY_SELECTION);
    expect(clickLine(EMPTY_SELECTION, hunks, 0, 5, false)).toBe(EMPTY_SELECTION);
    expect(clickLine(EMPTY_SELECTION, hunks, 9, 0, false)).toBe(EMPTY_SELECTION);
  });

  it("selects a range with shift, skipping context", () => {
    let sel = clickLine(EMPTY_SELECTION, hunks, 0, 1, false);
    sel = clickLine(sel, hunks, 0, 3, true);
    expect(selectedIndices(sel)).toEqual([1, 2, 3]);
    // Shift in the other direction from the same anchor.
    sel = clickLine(sel, hunks, 0, 2, true);
    expect(selectedIndices(sel)).toEqual([1, 2]);
  });

  it("starts over when clicking in another hunk", () => {
    let sel = clickLine(EMPTY_SELECTION, hunks, 0, 1, false);
    sel = clickLine(sel, hunks, 1, 1, true);
    expect(sel.hunk).toBe(1);
    expect(selectedIndices(sel)).toEqual([1]);
    expect(isLineSelected(sel, 1, 1)).toBe(true);
    expect(isLineSelected(sel, 0, 1)).toBe(false);
  });
});

describe("buildLineIndex", () => {
  it("maps line objects to their coordinates", () => {
    const index = buildLineIndex(hunks);
    expect(index.get(hunks[1].lines[1])).toEqual({ hunk: 1, line: 1 });
    expect(index.size).toBe(8);
  });
});

describe("reconcile", () => {
  it("keeps a valid selection and drops stale ones", () => {
    const sel = clickLine(EMPTY_SELECTION, hunks, 1, 0, false);
    expect(reconcile(sel, hunks)).toBe(sel);
    expect(reconcile(sel, [hunks[0]])).toBe(EMPTY_SELECTION);
    const shorter = [hunks[0], hunk([l("context")])];
    expect(reconcile(sel, shorter)).toBe(EMPTY_SELECTION);
  });
});
