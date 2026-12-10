/**
 * Scroll geometry of the virtualized list. Browsers cap the height of an element (about 33.5M px
 * in Chromium / WebView2), so with very many commits the scroll area is shrunk to
 * `MAX_SCROLL_HEIGHT` and the physical scroll offset is mapped linearly to a virtual one.
 * Everything else (visible rows, canvas drawing) works with the virtual offset.
 */

/** Largest scroll area height in px; well under every engine's element height limit. */
export const MAX_SCROLL_HEIGHT = 10_000_000;

/** Height in px of the whole (virtual) list. */
export function virtualHeight(rows: number, rowHeight: number): number {
  return rows * rowHeight;
}

/** Height in px of the scroll area (the virtual height, capped). */
export function scrollHeight(rows: number, rowHeight: number): number {
  return Math.min(virtualHeight(rows, rowHeight), MAX_SCROLL_HEIGHT);
}

/** Whether the list is taller than the scroll area and offsets must be scaled. */
export function isScaled(rows: number, rowHeight: number): boolean {
  return virtualHeight(rows, rowHeight) > MAX_SCROLL_HEIGHT;
}

/** Virtual offset (top of the visible window inside the whole list) of a physical `scrollTop`. */
export function toVirtualTop(
  scrollTop: number,
  rows: number,
  rowHeight: number,
  viewHeight: number,
): number {
  if (!isScaled(rows, rowHeight)) return scrollTop;
  const maxPhysical = scrollHeight(rows, rowHeight) - viewHeight;
  const maxVirtual = virtualHeight(rows, rowHeight) - viewHeight;
  if (maxPhysical <= 0) return 0;
  const ratio = Math.min(1, Math.max(0, scrollTop / maxPhysical));
  return Math.round(ratio * maxVirtual);
}

/** Physical `scrollTop` that shows the virtual offset `top`. Inverse of [`toVirtualTop`]. */
export function toScrollTop(
  top: number,
  rows: number,
  rowHeight: number,
  viewHeight: number,
): number {
  if (!isScaled(rows, rowHeight)) return top;
  const maxPhysical = scrollHeight(rows, rowHeight) - viewHeight;
  const maxVirtual = virtualHeight(rows, rowHeight) - viewHeight;
  if (maxVirtual <= 0) return 0;
  return Math.round(Math.min(1, Math.max(0, top / maxVirtual)) * maxPhysical);
}

/** Rows to render for a virtual offset: `[start, end)` including `overscan` rows each side. */
export function visibleRange(
  top: number,
  viewHeight: number,
  rows: number,
  rowHeight: number,
  overscan: number,
): { start: number; end: number } {
  const start = Math.max(0, Math.floor(top / rowHeight) - overscan);
  const end = Math.min(rows, Math.ceil((top + viewHeight) / rowHeight) + overscan);
  return { start, end: Math.max(start, end) };
}

/** New virtual offset that reveals the row at virtual `rowTop`. */
export function revealTop(
  current: number,
  rowTop: number,
  rowHeight: number,
  viewHeight: number,
  center: boolean,
): number {
  if (center) return rowTop - (viewHeight - rowHeight) / 2;
  if (rowTop < current) return rowTop;
  if (rowTop + rowHeight > current + viewHeight) return rowTop + rowHeight - viewHeight;
  return current;
}
