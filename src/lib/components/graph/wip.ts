import type { MessageKey } from "#lib/i18n/index.ts";

/**
 * The WIP row is a virtual row 0 shown above the commit rows when the working tree has
 * changes. Display indices include it; commit indices (graph rows) do not.
 */

export function rowOffset(hasWip: boolean): number {
  return hasWip ? 1 : 0;
}

/** Number of rows in the list. */
export function displayTotal(commitTotal: number, hasWip: boolean): number {
  return commitTotal + rowOffset(hasWip);
}

/** Commit row behind a display index; `null` for the WIP row itself. */
export function toCommitIndex(display: number, hasWip: boolean): number | null {
  if (hasWip && display === 0) return null;
  return display - rowOffset(hasWip);
}

/** Display index of a commit row. `-1` (the WIP pseudo index) maps to the WIP row. */
export function toDisplayIndex(commitIndex: number, hasWip: boolean): number {
  return commitIndex + rowOffset(hasWip);
}

/** Text of the WIP row message column. */
export function wipMessage(
  draftSummary: string,
  count: number,
  t: (key: MessageKey, params?: Record<string, string | number>) => string,
): string {
  const draft = draftSummary.trim();
  if (draft) return draft;
  return count === 1 ? t("wip.changedFiles.one") : t("wip.changedFiles", { count });
}

/** Display index selected after pressing a navigation key; `current` is -1 when nothing is. */
export function navigate(key: string, current: number, total: number, page: number): number | null {
  switch (key) {
    case "ArrowDown":
      return current + 1;
    case "ArrowUp":
      return current < 0 ? 0 : current - 1;
    case "PageDown":
      return current + page;
    case "PageUp":
      return current - page;
    case "Home":
      return 0;
    case "End":
      return total - 1;
    default:
      return null;
  }
}
