/** One entry of a context menu. */
export interface MenuItem {
  /** Action identifier handed to the selection handler. */
  id: string;
  label: string;
  disabled?: boolean;
  /** Keyboard shortcut shown at the right of the label. */
  hint?: string;
  /** Rendered in the danger color. */
  danger?: boolean;
  /** Draw a separator line before this item. */
  separator?: boolean;
  /** Submenu entries; the item itself is not selectable. */
  children?: MenuItem[];
}

/** Next enabled index when moving through `items` (wraps around); -1 when none are enabled. */
export function stepIndex(items: MenuItem[], from: number, direction: 1 | -1): number {
  const n = items.length;
  if (n === 0) return -1;
  let index = from;
  for (let i = 0; i < n; i++) {
    index = (index + direction + n) % n;
    if (!items[index].disabled) return index;
  }
  return -1;
}

/** Keeps a popup of `width` x `height` inside the viewport, starting at `x`, `y`. */
export function clampToViewport(
  x: number,
  y: number,
  width: number,
  height: number,
  viewportWidth: number,
  viewportHeight: number,
  margin = 4,
): { x: number; y: number } {
  return {
    x: Math.max(margin, Math.min(x, viewportWidth - width - margin)),
    y: Math.max(margin, Math.min(y, viewportHeight - height - margin)),
  };
}
