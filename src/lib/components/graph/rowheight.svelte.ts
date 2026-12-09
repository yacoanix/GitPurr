import { prefs } from "$lib/stores/prefs.svelte";
import { normalizeRowHeight } from "./constants";

/** Live row height used by the graph rows, the canvas and the scroll math. */
export const rowMetrics = $state({ height: normalizeRowHeight(prefs.rowHeight) as number });

/** Applies a row height at runtime (the caller persists it). */
export function setRowHeight(value: number): number {
  rowMetrics.height = normalizeRowHeight(value);
  return rowMetrics.height;
}
