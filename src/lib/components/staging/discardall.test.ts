import { describe, expect, it } from "vitest";
import type { FileChange } from "#lib/api/diff.ts";
import {
  DISCARD_DELAY_MS,
  canContinueDiscard,
  onlyUntrackedKept,
  canConfirmDiscard,
  remainingDelay,
  summarizeChanges,
} from "./discardall";

function file(path: string, status: FileChange["status"], submodule = false): FileChange {
  return {
    path,
    oldPath: null,
    status,
    additions: 0,
    deletions: 0,
    isBinary: false,
    submodule: submodule ? { oldSha: null, newSha: "abc" } : null,
  };
}

describe("summarizeChanges", () => {
  it("separates modified, staged and untracked files", () => {
    const summary = summarizeChanges(
      [file("a", "modified"), file("b", "added"), file("c", "deleted"), file("sub", "added", true)],
      [file("d", "added"), file("e", "modified")],
    );
    expect(summary).toEqual({ modified: 3, staged: 2, untracked: 1, total: 6 });
  });

  it("is empty without changes", () => {
    expect(summarizeChanges([], []).total).toBe(0);
  });
});

describe("final confirmation delay", () => {
  it("stays locked until the delay has passed", () => {
    expect(canConfirmDiscard(1000, 1000)).toBe(false);
    expect(canConfirmDiscard(1000, 1000 + DISCARD_DELAY_MS - 1)).toBe(false);
    expect(canConfirmDiscard(1000, 1000 + DISCARD_DELAY_MS)).toBe(true);
  });

  it("reports the time left and never goes out of range", () => {
    expect(remainingDelay(0, 500)).toBe(DISCARD_DELAY_MS - 500);
    expect(remainingDelay(0, 99_999)).toBe(0);
    expect(remainingDelay(1000, 0)).toBe(DISCARD_DELAY_MS);
  });
});

describe("canContinueDiscard", () => {
  const sum = (modified: number, staged: number, untracked: number) => ({
    modified,
    staged,
    untracked,
    total: modified + staged + untracked,
  });

  it("blocks when only untracked files changed and the option is off", () => {
    expect(canContinueDiscard(sum(0, 0, 3), false)).toBe(false);
    expect(onlyUntrackedKept(sum(0, 0, 3), false)).toBe(true);
  });

  it("allows it once the untracked option is ticked", () => {
    expect(canContinueDiscard(sum(0, 0, 3), true)).toBe(true);
    expect(onlyUntrackedKept(sum(0, 0, 3), true)).toBe(false);
  });

  it("allows it when tracked or staged changes exist", () => {
    expect(canContinueDiscard(sum(1, 0, 3), false)).toBe(true);
    expect(canContinueDiscard(sum(0, 2, 1), false)).toBe(true);
    expect(onlyUntrackedKept(sum(0, 2, 1), false)).toBe(false);
  });

  it("blocks when there is nothing at all", () => {
    expect(canContinueDiscard(sum(0, 0, 0), true)).toBe(false);
  });
});
