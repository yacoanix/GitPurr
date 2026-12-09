import { describe, expect, it } from "vitest";
import { ROW_HEIGHT, ROW_HEIGHT_OPTIONS, normalizeRowHeight } from "./constants";
import { rowCenterY } from "./draw";
import { rowMetrics, setRowHeight } from "./rowheight.svelte";

describe("row height", () => {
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
});
