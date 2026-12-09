import { describe, expect, it } from "vitest";
import { clampToViewport, stepIndex, type MenuItem } from "./menu";

const items: MenuItem[] = [
  { id: "a", label: "A" },
  { id: "b", label: "B", disabled: true },
  { id: "c", label: "C" },
];

describe("stepIndex", () => {
  it("skips disabled items and wraps around", () => {
    expect(stepIndex(items, -1, 1)).toBe(0);
    expect(stepIndex(items, 0, 1)).toBe(2);
    expect(stepIndex(items, 2, 1)).toBe(0);
    expect(stepIndex(items, 0, -1)).toBe(2);
  });

  it("returns -1 when nothing is selectable", () => {
    expect(stepIndex([], 0, 1)).toBe(-1);
    expect(stepIndex([{ id: "x", label: "X", disabled: true }], -1, 1)).toBe(-1);
  });
});

describe("clampToViewport", () => {
  it("moves the menu inside the window", () => {
    expect(clampToViewport(990, 700, 200, 150, 1000, 800)).toEqual({ x: 796, y: 646 });
    expect(clampToViewport(10, 20, 200, 150, 1000, 800)).toEqual({ x: 10, y: 20 });
    expect(clampToViewport(-5, -5, 200, 150, 1000, 800)).toEqual({ x: 4, y: 4 });
  });
});
