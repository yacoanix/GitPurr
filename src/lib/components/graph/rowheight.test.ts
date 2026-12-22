import { beforeEach, describe, expect, it } from "vitest";
import { prefs } from "#lib/stores/prefs.svelte.ts";
import { ROW_HEIGHT, ROW_HEIGHT_OPTIONS, normalizeRowHeight } from "./constants";
import { rowCenterY } from "./draw";
import {
  applyDensityToRows,
  effectiveRowHeight,
  rowMetrics,
  setRowHeight,
} from "./rowheight.svelte";

describe("row height", () => {
  beforeEach(() => {
    prefs.density = "compact";
    prefs.rowHeight = ROW_HEIGHT;
  });

  it("accepts only the supported heights", () => {
    expect(normalizeRowHeight(24)).toBe(24);
    expect(normalizeRowHeight(34)).toBe(34);
    expect(normalizeRowHeight(30)).toBe(ROW_HEIGHT);
    expect(normalizeRowHeight("28")).toBe(ROW_HEIGHT);
  });

  it("changes at runtime", () => {
    expect(setRowHeight(ROW_HEIGHT_OPTIONS.comfortable)).toBe(34);
    expect(rowMetrics.height).toBe(34);
    expect(rowCenterY(2, rowMetrics.height)).toBe(2 * 34 + 17);
    setRowHeight(99);
    expect(rowMetrics.height).toBe(ROW_HEIGHT);
  });

  it("adds the density to the chosen height", () => {
    expect(effectiveRowHeight(28, "compact")).toBe(28);
    expect(effectiveRowHeight(28, "comfortable")).toBe(32);
    prefs.density = "comfortable";
    applyDensityToRows();
    expect(rowMetrics.height).toBe(32);
    expect(setRowHeight(24)).toBe(24);
    expect(rowMetrics.height).toBe(28);
  });
});
