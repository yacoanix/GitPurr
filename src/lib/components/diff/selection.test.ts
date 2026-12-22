import { describe, expect, it } from "vitest";
import type { DiffLine, Hunk } from "#lib/api/diff.ts";
import {
  EMPTY_SELECTION,
  blockSelection,
  buildLineIndex,
  isLineSelected,
  rangeSelection,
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

// hunk 0: ctx, -a, +b, +c, ctx, -d, meta   hunk 1: -x, +y
const hunks = [
  hunk([l("context"), l("del"), l("add"), l("add"), l("context"), l("del"), l("meta")]),
  hunk([l("del"), l("add")]),
];

describe("rangeSelection", () => {
  it("selects a single changed line", () => {
    const sel = rangeSelection(hunks, 0, 2, 2);
    expect(selectedIndices(sel)).toEqual([2]);
    expect(sel.hunk).toBe(0);
    expect(sel.anchor).toBe(2);
  });

  it("covers the range in either direction", () => {
    expect(selectedIndices(rangeSelection(hunks, 0, 1, 3))).toEqual([1, 2, 3]);
    expect(selectedIndices(rangeSelection(hunks, 0, 3, 1))).toEqual([1, 2, 3]);
  });

  it("skips context and meta lines inside the range", () => {
    expect(selectedIndices(rangeSelection(hunks, 0, 1, 6))).toEqual([1, 2, 3, 5]);
  });

  it("is empty when the anchor is not a changed line or the hunk is unknown", () => {
    expect(rangeSelection(hunks, 0, 0, 3)).toBe(EMPTY_SELECTION);
    expect(rangeSelection(hunks, 0, 6, 6)).toBe(EMPTY_SELECTION);
    expect(rangeSelection(hunks, 9, 0, 0)).toBe(EMPTY_SELECTION);
    expect(rangeSelection(hunks, 0, 99, 99)).toBe(EMPTY_SELECTION);
  });

  it("is empty when the range holds no changed line", () => {
    expect(rangeSelection([hunk([l("context")])], 0, 0, 0)).toBe(EMPTY_SELECTION);
  });
});

describe("blockSelection", () => {
  it("selects the run of changed lines around the line", () => {
    expect(selectedIndices(blockSelection(hunks, 0, 2))).toEqual([1, 2, 3]);
    expect(selectedIndices(blockSelection(hunks, 0, 5))).toEqual([5]);
    expect(selectedIndices(blockSelection(hunks, 1, 0))).toEqual([0, 1]);
  });

  it("ignores context lines", () => {
    expect(blockSelection(hunks, 0, 0)).toBe(EMPTY_SELECTION);
    expect(blockSelection(hunks, 0, 4)).toBe(EMPTY_SELECTION);
  });
});

describe("isLineSelected", () => {
  it("only matches the selected hunk", () => {
    const sel = rangeSelection(hunks, 1, 0, 1);
    expect(isLineSelected(sel, 1, 1)).toBe(true);
    expect(isLineSelected(sel, 0, 1)).toBe(false);
    expect(isLineSelected(EMPTY_SELECTION, 0, 0)).toBe(false);
  });
});

describe("buildLineIndex", () => {
  it("maps line objects to their coordinates", () => {
    const index = buildLineIndex(hunks);
    expect(index.get(hunks[1].lines[1])).toEqual({ hunk: 1, line: 1 });
    expect(index.size).toBe(9);
  });
});
