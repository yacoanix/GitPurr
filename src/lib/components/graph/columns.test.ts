import { describe, expect, it } from "vitest";
import {
  DEFAULT_WIDTHS,
  MAX_GRAPH_WIDTH,
  MESSAGE_MIN,
  GRAPH_LABEL_WIDTH,
  MIN_GRAPH_WIDTH,
  clampGraphWidth,
  defaultGraphWidth,
  fitColumns,
  lanesOverflow,
  loadGraphWidth,
  resolveGraphWidth,
} from "./columns";
import { LANE_WIDTH } from "./constants";

describe("graph column width", () => {
  it("defaults to at most 8 lanes plus padding, at least the label", () => {
    expect(defaultGraphWidth(500)).toBe(8 * LANE_WIDTH + 8);
    expect(defaultGraphWidth(4)).toBe(4 * LANE_WIDTH + 8);
    expect(defaultGraphWidth(0)).toBe(MIN_GRAPH_WIDTH);
  });

  it("keeps the header label visible and at most 30 lanes", () => {
    expect(clampGraphWidth(1)).toBe(GRAPH_LABEL_WIDTH);
    expect(clampGraphWidth(99999)).toBe(MAX_GRAPH_WIDTH);
  });

  it("prefers the stored width over the default", () => {
    expect(resolveGraphWidth(3, null)).toBe(defaultGraphWidth(3));
    expect(resolveGraphWidth(3, 200)).toBe(200);
  });

  it("loads a stored width and ignores garbage", () => {
    expect(loadGraphWidth({ getItem: () => "200" })).toBe(200);
    expect(loadGraphWidth({ getItem: () => "x" })).toBeNull();
    expect(loadGraphWidth({ getItem: () => null })).toBeNull();
  });

  it("detects overflowing lanes", () => {
    expect(lanesOverflow(20, 150)).toBe(true);
    expect(lanesOverflow(2, 150)).toBe(false);
  });
});

describe("fitColumns", () => {
  it("leaves widths alone when everything fits", () => {
    const fit = fitColumns(DEFAULT_WIDTHS, 150, 2000);
    expect(fit.graph).toBe(150);
    expect(fit.ref).toBe(DEFAULT_WIDTHS.ref);
  });

  it("shrinks the graph first and keeps the message minimum", () => {
    const sum = (f: ReturnType<typeof fitColumns>) =>
      f.ref + f.graph + MESSAGE_MIN + f.author + f.date + f.sha;
    const fit = fitColumns(DEFAULT_WIDTHS, 400, 900);
    expect(sum(fit)).toBeLessThanOrEqual(900);
    expect(fit.ref).toBe(DEFAULT_WIDTHS.ref);
    expect(fit.sha).toBe(DEFAULT_WIDTHS.sha);
  });

  it("then shrinks the other columns, never the SHA", () => {
    const fit = fitColumns(DEFAULT_WIDTHS, 400, 600);
    expect(fit.graph).toBe(MIN_GRAPH_WIDTH);
    expect(fit.sha).toBe(DEFAULT_WIDTHS.sha);
    expect(fit.ref).toBeLessThan(DEFAULT_WIDTHS.ref);
  });

  it("drops the SHA width when the column is hidden", () => {
    expect(fitColumns(DEFAULT_WIDTHS, 150, 2000, false).sha).toBe(0);
  });
});
