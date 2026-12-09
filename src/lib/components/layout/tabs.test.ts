import { describe, expect, it } from "vitest";
import {
  cycleTab,
  dropIndex,
  moveItem,
  othersOf,
  reorderIds,
  rightOf,
  tabForDigit,
  tabMenu,
} from "./tabs";

const ids = ["a", "b", "c", "d"];

describe("tab reorder", () => {
  it("moves an item forward and backward", () => {
    expect(moveItem(ids, 0, 2)).toEqual(["b", "c", "a", "d"]);
    expect(moveItem(ids, 3, 0)).toEqual(["d", "a", "b", "c"]);
  });

  it("clamps targets and ignores bad sources", () => {
    expect(moveItem(ids, 1, 99)).toEqual(["a", "c", "d", "b"]);
    expect(moveItem(ids, 1, -5)).toEqual(["b", "a", "c", "d"]);
    expect(moveItem(ids, 9, 0)).toEqual(ids);
  });

  it("does not mutate the input", () => {
    moveItem(ids, 0, 3);
    expect(ids).toEqual(["a", "b", "c", "d"]);
  });

  it("reorders by id", () => {
    expect(reorderIds(ids, "c", 0)).toEqual(["c", "a", "b", "d"]);
    expect(reorderIds(ids, "zzz", 0)).toEqual(ids);
  });

  it("finds the drop index from the centers of the other tabs", () => {
    const centers = [50, 150, 250];
    expect(dropIndex(centers, 10)).toBe(0);
    expect(dropIndex(centers, 160)).toBe(2);
    expect(dropIndex(centers, 900)).toBe(3);
    expect(dropIndex([], 5)).toBe(0);
  });
});

describe("tab navigation", () => {
  it("cycles with wrap-around", () => {
    expect(cycleTab(ids, "a", 1)).toBe("b");
    expect(cycleTab(ids, "d", 1)).toBe("a");
    expect(cycleTab(ids, "a", -1)).toBe("d");
    expect(cycleTab(ids, null, 1)).toBe("a");
    expect(cycleTab([], "a", 1)).toBeNull();
  });

  it("maps digits to tabs, 9 being the last", () => {
    expect(tabForDigit(ids, 1)).toBe("a");
    expect(tabForDigit(ids, 4)).toBe("d");
    expect(tabForDigit(ids, 5)).toBeNull();
    expect(tabForDigit(ids, 9)).toBe("d");
    expect(tabForDigit([], 1)).toBeNull();
  });
});

describe("tab menu", () => {
  it("selects the tabs to close", () => {
    expect(othersOf(ids, "b")).toEqual(["a", "c", "d"]);
    expect(rightOf(ids, "b")).toEqual(["c", "d"]);
    expect(rightOf(ids, "zzz")).toEqual([]);
  });

  it("disables entries that would close nothing", () => {
    const items = tabMenu(["a"], "a");
    expect(items.find((i) => i.id === "close-others")?.disabled).toBe(true);
    expect(items.find((i) => i.id === "close-right")?.disabled).toBe(true);
    const many = tabMenu(ids, "a");
    expect(many.find((i) => i.id === "close-right")?.disabled).toBe(false);
    expect(many.map((i) => i.id)).toEqual([
      "close",
      "close-others",
      "close-right",
      "copy-path",
      "reveal",
      "terminal",
    ]);
  });
});
