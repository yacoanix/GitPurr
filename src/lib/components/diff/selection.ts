import type { DiffLine, Hunk } from "$lib/api/diff";

/** Selected changed lines of ONE hunk (indices into `hunk.lines`). */
export interface LineSelection {
  hunk: number | null;
  lines: ReadonlySet<number>;
  /** Last clicked line, start of a shift range. */
  anchor: number | null;
}

export const EMPTY_SELECTION: LineSelection = { hunk: null, lines: new Set(), anchor: null };

export interface LineRef {
  hunk: number;
  line: number;
}

/** Only additions and deletions can be selected. */
export function isSelectable(line: DiffLine): boolean {
  return line.kind === "add" || line.kind === "del";
}

/** Maps every diff line object to its hunk and line index. */
export function buildLineIndex(hunks: Hunk[]): Map<DiffLine, LineRef> {
  const map = new Map<DiffLine, LineRef>();
  hunks.forEach((h, hunk) => h.lines.forEach((l, line) => map.set(l, { hunk, line })));
  return map;
}

/**
 * Applies a click on a line gutter. A plain click toggles the line; shift-click selects the
 * changed lines between the anchor and the clicked line. Selections never span hunks: a click
 * in another hunk starts over.
 */
export function clickLine(
  sel: LineSelection,
  hunks: Hunk[],
  hunk: number,
  line: number,
  shift: boolean,
): LineSelection {
  const target = hunks[hunk]?.lines[line];
  if (!target || !isSelectable(target)) return sel;
  if (sel.hunk !== hunk) {
    return { hunk, lines: new Set([line]), anchor: line };
  }
  if (shift && sel.anchor !== null) {
    const [from, to] = sel.anchor <= line ? [sel.anchor, line] : [line, sel.anchor];
    const lines = new Set<number>();
    hunks[hunk].lines.forEach((l, i) => {
      if (i >= from && i <= to && isSelectable(l)) lines.add(i);
    });
    return { hunk, lines, anchor: sel.anchor };
  }
  const lines = new Set(sel.lines);
  if (!lines.delete(line)) lines.add(line);
  if (lines.size === 0) return EMPTY_SELECTION;
  return { hunk, lines, anchor: line };
}

/** Sorted selected line indices. */
export function selectedIndices(sel: LineSelection): number[] {
  return [...sel.lines].sort((a, b) => a - b);
}

export function isLineSelected(sel: LineSelection, hunk: number, line: number): boolean {
  return sel.hunk === hunk && sel.lines.has(line);
}

/** Drops the selection when the hunks changed under it (e.g. after a refresh). */
export function reconcile(sel: LineSelection, hunks: Hunk[]): LineSelection {
  if (sel.hunk === null) return sel;
  const h = hunks[sel.hunk];
  if (!h) return EMPTY_SELECTION;
  for (const i of sel.lines) {
    if (!h.lines[i] || !isSelectable(h.lines[i])) return EMPTY_SELECTION;
  }
  return sel;
}
