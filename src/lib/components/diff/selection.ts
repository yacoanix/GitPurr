import type { DiffLine, Hunk } from "#lib/api/diff.ts";

/**
 * Changed lines of ONE hunk (indices into `hunk.lines`) being picked by a drag or click.
 * Picking is the action: the selection is applied (staged or unstaged) as soon as the mouse
 * button is released, so it only lives for the length of a gesture and the refresh after it.
 */
export interface LineSelection {
  hunk: number | null;
  lines: ReadonlySet<number>;
  /** Line where the gesture started. */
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
 * The changed lines between `anchor` and `line` (inclusive, either order) of one hunk, skipping
 * context. Empty when `anchor` is not a changed line of that hunk. Selections never span hunks:
 * a patch applies to one hunk at a time.
 */
export function rangeSelection(
  hunks: Hunk[],
  hunk: number,
  anchor: number,
  line: number,
): LineSelection {
  const lines = hunks[hunk]?.lines;
  if (!lines || !lines[anchor] || !isSelectable(lines[anchor])) return EMPTY_SELECTION;
  const [from, to] = anchor <= line ? [anchor, line] : [line, anchor];
  const picked = new Set<number>();
  for (let i = from; i <= to && i < lines.length; i++) {
    if (i >= 0 && isSelectable(lines[i])) picked.add(i);
  }
  return picked.size === 0 ? EMPTY_SELECTION : { hunk, lines: picked, anchor };
}

/** The whole run of changed lines (no context in between) that contains `line`. */
export function blockSelection(hunks: Hunk[], hunk: number, line: number): LineSelection {
  const lines = hunks[hunk]?.lines;
  if (!lines || !lines[line] || !isSelectable(lines[line])) return EMPTY_SELECTION;
  let from = line;
  while (from > 0 && isSelectable(lines[from - 1])) from--;
  let to = line;
  while (to + 1 < lines.length && isSelectable(lines[to + 1])) to++;
  return rangeSelection(hunks, hunk, from, to);
}

/** Sorted selected line indices. */
export function selectedIndices(sel: LineSelection): number[] {
  return [...sel.lines].sort((a, b) => a - b);
}

export function isLineSelected(sel: LineSelection, hunk: number, line: number): boolean {
  return sel.hunk === hunk && sel.lines.has(line);
}
