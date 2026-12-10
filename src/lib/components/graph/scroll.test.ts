import { describe, expect, it } from "vitest";
import {
  MAX_SCROLL_HEIGHT,
  isScaled,
  revealTop,
  scrollHeight,
  toScrollTop,
  toVirtualTop,
  visibleRange,
} from "./scroll";

const RH = 28;
const VIEW = 600;

describe("scroll geometry", () => {
  it("is the identity for lists that fit", () => {
    expect(isScaled(80_000, RH)).toBe(false);
    expect(scrollHeight(80_000, RH)).toBe(80_000 * RH);
    expect(toVirtualTop(12345, 80_000, RH, VIEW)).toBe(12345);
    expect(toScrollTop(12345, 80_000, RH, VIEW)).toBe(12345);
  });

  it("caps the scroll area below the browser element height limit", () => {
    const rows = 3_000_000;
    expect(isScaled(rows, RH)).toBe(true);
    expect(scrollHeight(rows, RH)).toBe(MAX_SCROLL_HEIGHT);
    expect(MAX_SCROLL_HEIGHT).toBeLessThan(33_554_428);
  });

  it("maps the ends of the scrollbar to the first and last row", () => {
    const rows = 3_000_000;
    const maxPhysical = scrollHeight(rows, RH) - VIEW;
    expect(toVirtualTop(0, rows, RH, VIEW)).toBe(0);
    const bottom = toVirtualTop(maxPhysical, rows, RH, VIEW);
    expect(bottom).toBe(rows * RH - VIEW);
    const { end } = visibleRange(bottom, VIEW, rows, RH, 10);
    expect(end).toBe(rows);
  });

  it("round-trips with sub-row precision", () => {
    const rows = 3_000_000;
    for (const top of [0, 1_000_000, 42_000_000, rows * RH - VIEW]) {
      const back = toVirtualTop(toScrollTop(top, rows, RH, VIEW), rows, RH, VIEW);
      expect(Math.abs(back - top)).toBeLessThanOrEqual(Math.ceil((rows * RH) / MAX_SCROLL_HEIGHT));
    }
  });

  it("every row is reachable by scrolling in a huge list", () => {
    const rows = 10_000_000;
    const maxPhysical = scrollHeight(rows, RH) - VIEW;
    let lastSeen = 0;
    for (let s = 0; s <= maxPhysical; s += Math.floor(maxPhysical / 5000)) {
      lastSeen = visibleRange(toVirtualTop(s, rows, RH, VIEW), VIEW, rows, RH, 0).end;
    }
    expect(lastSeen).toBeGreaterThan(rows * 0.99);
  });

  it("computes the visible range with overscan, clamped", () => {
    expect(visibleRange(0, VIEW, 1000, RH, 10)).toEqual({ start: 0, end: 32 });
    expect(visibleRange(280, VIEW, 5, RH, 10)).toEqual({ start: 0, end: 5 });
    expect(visibleRange(0, VIEW, 0, RH, 10)).toEqual({ start: 0, end: 0 });
  });

  it("reveals rows with the minimum scroll or centered", () => {
    expect(revealTop(100, 50, RH, VIEW, false)).toBe(50);
    expect(revealTop(100, 100 + VIEW, RH, VIEW, false)).toBe(100 + RH);
    expect(revealTop(100, 200, RH, VIEW, false)).toBe(100);
    expect(revealTop(0, 1000, RH, VIEW, true)).toBe(1000 - (VIEW - RH) / 2);
  });
});
