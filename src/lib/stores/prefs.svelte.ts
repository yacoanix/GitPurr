export type FileView = "list" | "tree";
export type DiffMode = "unified" | "split";

export const DETAIL_MIN_WIDTH = 280;
export const DETAIL_DEFAULT_WIDTH = 360;
const KEY = "gitpurr.prefs";

interface Prefs {
  detailWidth: number;
  fileView: FileView;
  diffMode: DiffMode;
}

/** Keeps the detail panel between 280px and half of the window. */
export function clampDetailWidth(width: number, windowWidth: number): number {
  const max = Math.max(DETAIL_MIN_WIDTH, Math.floor(windowWidth / 2));
  return Math.round(Math.min(max, Math.max(DETAIL_MIN_WIDTH, width)));
}

/** Parses stored preferences, ignoring anything invalid. */
export function parsePrefs(raw: string | null | undefined): Prefs {
  const prefs: Prefs = { detailWidth: DETAIL_DEFAULT_WIDTH, fileView: "list", diffMode: "unified" };
  try {
    const saved: unknown = JSON.parse(raw ?? "null");
    if (saved && typeof saved === "object") {
      const s = saved as Record<string, unknown>;
      if (typeof s.detailWidth === "number" && Number.isFinite(s.detailWidth)) {
        prefs.detailWidth = Math.max(DETAIL_MIN_WIDTH, s.detailWidth);
      }
      if (s.fileView === "list" || s.fileView === "tree") prefs.fileView = s.fileView;
      if (s.diffMode === "unified" || s.diffMode === "split") prefs.diffMode = s.diffMode;
    }
  } catch {
    // Corrupt storage: use defaults.
  }
  return prefs;
}

function read(): string | null {
  try {
    return globalThis.localStorage?.getItem(KEY) ?? null;
  } catch {
    return null;
  }
}

/** Persisted UI preferences of the detail panel and diff view. */
export const prefs = $state<Prefs>(parsePrefs(read()));

export function savePrefs(): void {
  try {
    globalThis.localStorage?.setItem(KEY, JSON.stringify(prefs));
  } catch {
    // Persistence is best-effort.
  }
}
