import { prefs } from "#lib/stores/prefs.svelte.ts";
import { densityRowExtra, type Density } from "#lib/themes/appearance.ts";
import { normalizeRowHeight } from "./constants";

/** Effective row height: the chosen height plus what the density adds. */
export function effectiveRowHeight(base: number, density: Density): number {
  return normalizeRowHeight(base) + densityRowExtra(density);
}

/** Live row height used by the graph rows, the canvas and the scroll math. */
export const rowMetrics = $state({ height: effectiveRowHeight(prefs.rowHeight, prefs.density) });

/** Applies a row height at runtime (the caller persists it); returns the chosen base height. */
export function setRowHeight(value: number): number {
  const base = normalizeRowHeight(value);
  rowMetrics.height = effectiveRowHeight(base, prefs.density);
  return base;
}

/** Re-applies the row height after the density changed. */
export function applyDensityToRows(): void {
  rowMetrics.height = effectiveRowHeight(prefs.rowHeight, prefs.density);
}
