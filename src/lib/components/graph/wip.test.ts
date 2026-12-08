import { describe, expect, it } from "vitest";
import {
  displayTotal,
  navigate,
  rowOffset,
  toCommitIndex,
  toDisplayIndex,
  wipMessage,
} from "./wip";

const t = (key: string, params?: Record<string, string | number>) =>
  params ? `${key}:${params.count}` : key;

describe("WIP row offset", () => {
  it("adds one virtual row only when there are changes", () => {
    expect(rowOffset(true)).toBe(1);
    expect(rowOffset(false)).toBe(0);
    expect(displayTotal(10, true)).toBe(11);
    expect(displayTotal(10, false)).toBe(10);
  });

  it("maps display indices to commit indices", () => {
    expect(toCommitIndex(0, true)).toBeNull();
    expect(toCommitIndex(1, true)).toBe(0);
    expect(toCommitIndex(5, true)).toBe(4);
    expect(toCommitIndex(0, false)).toBe(0);
    expect(toCommitIndex(5, false)).toBe(5);
  });

  it("maps commit indices to display indices, -1 being the WIP row", () => {
    expect(toDisplayIndex(0, true)).toBe(1);
    expect(toDisplayIndex(-1, true)).toBe(0);
    expect(toDisplayIndex(3, false)).toBe(3);
  });

  it("round trips", () => {
    for (const wip of [true, false]) {
      for (let i = 0; i < 5; i++) expect(toCommitIndex(toDisplayIndex(i, wip), wip)).toBe(i);
    }
  });
});

describe("wipMessage", () => {
  it("shows the draft summary when typed", () => {
    expect(wipMessage("  fix bug ", 3, t)).toBe("fix bug");
  });
  it("falls back to the changed file count", () => {
    expect(wipMessage("", 3, t)).toBe("wip.changedFiles:3");
    expect(wipMessage("  ", 1, t)).toBe("wip.changedFiles.one");
  });
});

describe("navigate", () => {
  it("moves through the display rows", () => {
    expect(navigate("ArrowDown", -1, 10, 5)).toBe(0);
    expect(navigate("ArrowUp", -1, 10, 5)).toBe(0);
    expect(navigate("ArrowUp", 3, 10, 5)).toBe(2);
    expect(navigate("PageDown", 2, 10, 5)).toBe(7);
    expect(navigate("End", 2, 10, 5)).toBe(9);
    expect(navigate("Home", 2, 10, 5)).toBe(0);
    expect(navigate("x", 2, 10, 5)).toBeNull();
  });
});
