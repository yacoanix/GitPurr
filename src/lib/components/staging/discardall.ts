import type { FileChange } from "$lib/api/diff";

/** How long the final "discard everything" button stays disabled. */
export const DISCARD_DELAY_MS = 2000;

export interface DiscardSummary {
  /** Tracked files with unstaged changes. */
  modified: number;
  /** Files with staged changes. */
  staged: number;
  /** New files git does not know yet. */
  untracked: number;
  total: number;
}

/** Splits the working tree changes into what the discard dialog reports. */
export function summarizeChanges(unstaged: FileChange[], staged: FileChange[]): DiscardSummary {
  const untracked = unstaged.filter((f) => f.status === "added" && !f.submodule).length;
  const modified = unstaged.length - untracked;
  return {
    modified,
    staged: staged.length,
    untracked,
    total: modified + staged.length + untracked,
  };
}

/** Milliseconds left before the final confirmation unlocks (0 once it is enabled). */
export function remainingDelay(startedAt: number, now: number, delay = DISCARD_DELAY_MS): number {
  return Math.min(delay, Math.max(0, delay - (now - startedAt)));
}

/** Whether the final button can be pressed at time `now`. */
export function canConfirmDiscard(startedAt: number, now: number, delay = DISCARD_DELAY_MS) {
  return remainingDelay(startedAt, now, delay) === 0;
}
