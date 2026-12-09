export type FileView = "list" | "tree";
export type DiffMode = "unified" | "split";
/** Minutes between automatic fetches; 0 turns it off. */
export type AutoFetchMinutes = 0 | 5 | 10 | 15 | 30;
/** `config` leaves the choice to the git configuration. */
export type PullPref = "config" | "ff-only" | "merge" | "rebase";
export type LocalePref = "en" | "es";

export const AUTO_FETCH_OPTIONS: readonly AutoFetchMinutes[] = [0, 5, 10, 15, 30];
export const PULL_PREFS: readonly PullPref[] = ["config", "ff-only", "merge", "rebase"];
export const DEFAULT_AUTO_FETCH: AutoFetchMinutes = 10;

export const DETAIL_MIN_WIDTH = 280;
export const DETAIL_DEFAULT_WIDTH = 360;
const KEY = "gitpurr.prefs";

export interface Prefs {
  detailWidth: number;
  fileView: FileView;
  diffMode: DiffMode;
  autoFetchMinutes: AutoFetchMinutes;
  pullMode: PullPref;
  /** Chosen language; `null` follows the system. */
  locale: LocalePref | null;
}

/** Keeps the detail panel between 280px and half of the window. */
export function clampDetailWidth(width: number, windowWidth: number): number {
  const max = Math.max(DETAIL_MIN_WIDTH, Math.floor(windowWidth / 2));
  return Math.round(Math.min(max, Math.max(DETAIL_MIN_WIDTH, width)));
}

/** Parses stored preferences, ignoring anything invalid. */
export function parsePrefs(raw: string | null | undefined): Prefs {
  const prefs: Prefs = {
    detailWidth: DETAIL_DEFAULT_WIDTH,
    fileView: "list",
    diffMode: "unified",
    autoFetchMinutes: DEFAULT_AUTO_FETCH,
    pullMode: "config",
    locale: null,
  };
  try {
    const saved: unknown = JSON.parse(raw ?? "null");
    if (saved && typeof saved === "object") {
      const s = saved as Record<string, unknown>;
      if (typeof s.detailWidth === "number" && Number.isFinite(s.detailWidth)) {
        prefs.detailWidth = Math.max(DETAIL_MIN_WIDTH, s.detailWidth);
      }
      if (s.fileView === "list" || s.fileView === "tree") prefs.fileView = s.fileView;
      if (s.diffMode === "unified" || s.diffMode === "split") prefs.diffMode = s.diffMode;
      if (AUTO_FETCH_OPTIONS.includes(s.autoFetchMinutes as AutoFetchMinutes)) {
        prefs.autoFetchMinutes = s.autoFetchMinutes as AutoFetchMinutes;
      }
      if (PULL_PREFS.includes(s.pullMode as PullPref)) prefs.pullMode = s.pullMode as PullPref;
      if (s.locale === "en" || s.locale === "es") prefs.locale = s.locale;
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
