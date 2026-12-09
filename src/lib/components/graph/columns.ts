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
