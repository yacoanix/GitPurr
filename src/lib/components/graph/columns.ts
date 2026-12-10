import { LANE_WIDTH } from "./constants";

export interface ColumnWidths {
  ref: number;
  author: number;
  date: number;
  sha: number;
}

export type ResizableColumn = keyof ColumnWidths;

export const COLUMNS_KEY = "gitpurr.graph.columns";
// Keep fixed columns compact so the flexible message column gets most of the space.
export const DEFAULT_WIDTHS: ColumnWidths = { ref: 170, author: 120, date: 100, sha: 72 };
export const MIN_WIDTHS: ColumnWidths = { ref: 80, author: 70, date: 70, sha: 56 };
export const MAX_WIDTH = 600;

export function clampWidth(column: ResizableColumn, width: number): number {
  return Math.round(Math.min(MAX_WIDTH, Math.max(MIN_WIDTHS[column], width)));
}

export function loadWidths(storage: Pick<Storage, "getItem"> | undefined): ColumnWidths {
  const widths = { ...DEFAULT_WIDTHS };
  try {
    const saved: unknown = JSON.parse(storage?.getItem(COLUMNS_KEY) ?? "null");
    if (saved && typeof saved === "object") {
      for (const key of Object.keys(widths) as ResizableColumn[]) {
        const value = (saved as Record<string, unknown>)[key];
        if (typeof value === "number" && Number.isFinite(value)) {
          widths[key] = clampWidth(key, value);
        }
      }
    }
  } catch {
    // Corrupt or unavailable storage: use defaults.
  }
  return widths;
}

export function saveWidths(storage: Pick<Storage, "setItem"> | undefined, widths: ColumnWidths) {
  try {
    storage?.setItem(COLUMNS_KEY, JSON.stringify(widths));
  } catch {
    // Persistence is best-effort.
  }
}

export const GRAPH_KEY = "gitpurr.graph.width";
/** Extra room around the lanes inside the graph column. */
export const GRAPH_PADDING = 8;
export const MIN_GRAPH_LANES = 2;
export const MAX_GRAPH_LANES = 30;
export const DEFAULT_GRAPH_LANES = 8;
/** The message column never gets narrower than this; the other columns give way first. */
export const MESSAGE_MIN = 160;

/** Room the column header label ("GRAPH" / "GRAFO") needs, padding included. */
export const GRAPH_LABEL_WIDTH = 64;
export const MIN_GRAPH_WIDTH = Math.max(
  MIN_GRAPH_LANES * LANE_WIDTH + GRAPH_PADDING,
  GRAPH_LABEL_WIDTH,
);
export const MAX_GRAPH_WIDTH = MAX_GRAPH_LANES * LANE_WIDTH + GRAPH_PADDING;

export function clampGraphWidth(width: number): number {
  return Math.round(Math.min(MAX_GRAPH_WIDTH, Math.max(MIN_GRAPH_WIDTH, width)));
}

/** Width that fits the lanes of the repository, capped at 8 lanes. */
export function defaultGraphWidth(maxColumns: number): number {
  const lanes = Math.min(Math.max(1, maxColumns), DEFAULT_GRAPH_LANES);
  return clampGraphWidth(lanes * LANE_WIDTH + GRAPH_PADDING);
}

/** The width the user chose, or the default for `maxColumns` when none was stored. */
export function resolveGraphWidth(maxColumns: number, stored: number | null): number {
  return stored === null ? defaultGraphWidth(maxColumns) : clampGraphWidth(stored);
}

/** True when lanes extend past the visible graph column (a fade is drawn). */
export function lanesOverflow(maxColumns: number, graphWidth: number): boolean {
  return maxColumns * LANE_WIDTH + GRAPH_PADDING > graphWidth;
}

export function loadGraphWidth(storage: Pick<Storage, "getItem"> | undefined): number | null {
  try {
    const value: unknown = JSON.parse(storage?.getItem(GRAPH_KEY) ?? "null");
    if (typeof value === "number" && Number.isFinite(value)) return clampGraphWidth(value);
  } catch {
    // Corrupt or unavailable storage: use the default.
  }
  return null;
}

export function saveGraphWidth(storage: Pick<Storage, "setItem"> | undefined, width: number) {
  try {
    storage?.setItem(GRAPH_KEY, JSON.stringify(width));
  } catch {
    // Persistence is best-effort.
  }
}

export interface FittedColumns extends ColumnWidths {
  graph: number;
}

/**
 * Shrinks columns so that the message column keeps `MESSAGE_MIN` and the SHA column stays
 * visible inside `available` px: first the graph, then refs, author and date give way.
 */
export function fitColumns(
  widths: ColumnWidths,
  graph: number,
  available: number,
  showSha = true,
): FittedColumns {
  const out: FittedColumns = { ...widths, graph };
  if (!showSha) out.sha = 0;
  if (available <= 0) return out;
  let excess = out.ref + out.graph + MESSAGE_MIN + out.author + out.date + out.sha - available;
  const steps: [keyof FittedColumns, number][] = [
    ["graph", MIN_GRAPH_WIDTH],
    ["ref", MIN_WIDTHS.ref],
    ["author", MIN_WIDTHS.author],
    ["date", MIN_WIDTHS.date],
  ];
  for (const [key, min] of steps) {
    if (excess <= 0) break;
    const cut = Math.min(excess, Math.max(0, out[key] - min));
    out[key] -= cut;
    excess -= cut;
  }
  return out;
}
