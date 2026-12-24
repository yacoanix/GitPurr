import { normalizeRowHeight } from "#lib/components/graph/constants.ts";
import {
  DENSITY_DEFAULT,
  UI_FONT_DEFAULT,
  clampUiFontSize,
  isDensity,
  isDiffFont,
  type Density,
} from "#lib/themes/appearance.ts";
import { defaultCustom, sanitizeCustom, type CustomTheme } from "#lib/themes/custom.ts";
import { defaultAiPrefs, parseAiPrefs, type AiPrefs } from "#lib/stores/ai.ts";
import { isTextEncodingId, type TextEncodingId } from "#lib/api/encoding.ts";

export type FileView = "list" | "tree";
export type DiffMode = "unified" | "split" | "file";
/** Minutes between automatic fetches; 0 turns it off. */
export type AutoFetchMinutes = 0 | 5 | 10 | 15 | 30;
/** `config` leaves the choice to the git configuration. */
export type PullPref = "config" | "ff-only" | "merge" | "rebase";
export type LocalePref = "en" | "es";
/** `system` follows `prefers-color-scheme`; `custom` uses the editable theme. */
export type ThemeChoice = "dark" | "light" | "system" | "custom";
export type DateFormat = "relative" | "absolute";
export type CloneProtocolPref = "https" | "ssh";

export const THEME_CHOICES: readonly ThemeChoice[] = ["dark", "light", "system", "custom"];
export const DATE_FORMATS: readonly DateFormat[] = ["relative", "absolute"];
export const CLONE_PROTOCOLS: readonly CloneProtocolPref[] = ["https", "ssh"];
export const DIFF_MODES: readonly DiffMode[] = ["unified", "split", "file"];
/** Key used before the theme moved into the preferences. */
export const LEGACY_THEME_KEY = "gitpurr.theme";

export const AUTO_FETCH_OPTIONS: readonly AutoFetchMinutes[] = [0, 5, 10, 15, 30];
export const PULL_PREFS: readonly PullPref[] = ["config", "ff-only", "merge", "rebase"];
export const DEFAULT_AUTO_FETCH: AutoFetchMinutes = 10;

export const DETAIL_MIN_WIDTH = 280;
export const DETAIL_DEFAULT_WIDTH = 360;
export const SIDEBAR_MIN_WIDTH = 180;
export const SIDEBAR_MAX_WIDTH = 420;
export const SIDEBAR_DEFAULT_WIDTH = 240;
const KEY = "gitpurr.prefs";
/** Commands the palette remembers as recently used. */
export const PALETTE_RECENT_MAX = 6;

/** `recent` with `id` moved to the front, capped. */
export function rememberPaletteCommand(recent: readonly string[], id: string): string[] {
  return [id, ...recent.filter((r) => r !== id)].slice(0, PALETTE_RECENT_MAX);
}

export interface Prefs {
  detailWidth: number;
  fileView: FileView;
  diffMode: DiffMode;
  /** Ignore whitespace changes when showing diffs. */
  diffIgnoreWhitespace: boolean;
  autoFetchMinutes: AutoFetchMinutes;
  /** Remove remote-tracking branches that no longer exist on the remote when fetching. */
  fetchPrune: boolean;
  pullMode: PullPref;
  /** Stash local changes before pulling and re-apply them afterwards. */
  pullAutostash: boolean;
  /** Chosen language; `null` follows the system. */
  locale: LocalePref | null;
  theme: ThemeChoice;
  customTheme: CustomTheme;
  /** UI font size in px (12 to 16). */
  uiFontSize: number;
  /** Interface density (spacing of toolbar, tabs, lists and graph rows). */
  density: Density;
  /** Graph row height in px (24, 28 or 34), before the density is added. */
  rowHeight: number;
  dateFormat: DateFormat;
  showAvatars: boolean;
  showSha: boolean;
  /** Id of the monospace font of the diff view. */
  diffFont: string;
  openLastTabs: boolean;
  /** Folder one-click clones go to; empty means `~/Projects`. */
  cloneFolder: string;
  /** Clone URL form used by one-click clones and publishing. */
  cloneProtocol: CloneProtocolPref;
  confirmDestructive: boolean;
  /** Look for a new version shortly after startup. */
  autoCheckUpdates: boolean;
  sidebarWidth: number;
  sidebarCollapsed: boolean;
  detailCollapsed: boolean;
  /** Default text encoding of file contents; repositories may override it. */
  textEncoding: TextEncodingId;
  /** Per-repository override of `textEncoding`, keyed by repository path. */
  repoEncodings: Record<string, TextEncodingId>;
  /** Optional AI commit messages. */
  ai: AiPrefs;
  /** Folders of other GitPurr installs whose "duplicate install" warning was dismissed. */
  dismissedInstalls: string[];
  /** Repositories whose "commits use the wrong account identity" notice was dismissed. */
  identityIgnored: string[];
  /** Ids of the command palette entries used last, newest first. */
  paletteRecent: string[];
}

/** Keeps the sidebar between 180 and 420 px. */
export function clampSidebarWidth(width: number): number {
  return Math.round(Math.min(SIDEBAR_MAX_WIDTH, Math.max(SIDEBAR_MIN_WIDTH, width)));
}

/** Keeps the detail panel between 280px and half of the window. */
export function clampDetailWidth(width: number, windowWidth: number): number {
  const max = Math.max(DETAIL_MIN_WIDTH, Math.floor(windowWidth / 2));
  return Math.round(Math.min(max, Math.max(DETAIL_MIN_WIDTH, width)));
}

/** Keeps the valid entries of the stored per-repository encodings. */
function parseRepoEncodings(raw: unknown): Record<string, TextEncodingId> {
  const out: Record<string, TextEncodingId> = {};
  if (!raw || typeof raw !== "object") return out;
  for (const [repo, id] of Object.entries(raw)) {
    if (isTextEncodingId(id)) out[repo] = id;
  }
  return out;
}

/** Parses stored preferences, ignoring anything invalid. */
export function parsePrefs(raw: string | null | undefined, legacyTheme?: string | null): Prefs {
  const prefs: Prefs = {
    detailWidth: DETAIL_DEFAULT_WIDTH,
    fileView: "list",
    diffMode: "unified",
    diffIgnoreWhitespace: false,
    autoFetchMinutes: DEFAULT_AUTO_FETCH,
    fetchPrune: false,
    pullMode: "config",
    pullAutostash: true,
    locale: null,
    theme: THEME_CHOICES.includes(legacyTheme as ThemeChoice)
      ? (legacyTheme as ThemeChoice)
      : "dark",
    customTheme: defaultCustom("dark"),
    uiFontSize: UI_FONT_DEFAULT,
    density: DENSITY_DEFAULT,
    rowHeight: normalizeRowHeight(undefined),
    dateFormat: "relative",
    showAvatars: true,
    showSha: true,
    diffFont: "default",
    openLastTabs: true,
    cloneFolder: "",
    cloneProtocol: "https",
    confirmDestructive: true,
    autoCheckUpdates: true,
    sidebarWidth: SIDEBAR_DEFAULT_WIDTH,
    sidebarCollapsed: false,
    detailCollapsed: false,
    textEncoding: "auto",
    repoEncodings: {},
    ai: defaultAiPrefs(),
    dismissedInstalls: [],
    identityIgnored: [],
    paletteRecent: [],
  };
  try {
    const saved: unknown = JSON.parse(raw ?? "null");
    if (saved && typeof saved === "object") {
      const s = saved as Record<string, unknown>;
      if (typeof s.detailWidth === "number" && Number.isFinite(s.detailWidth)) {
        prefs.detailWidth = Math.max(DETAIL_MIN_WIDTH, s.detailWidth);
      }
      if (s.fileView === "list" || s.fileView === "tree") prefs.fileView = s.fileView;
      if (DIFF_MODES.includes(s.diffMode as DiffMode)) prefs.diffMode = s.diffMode as DiffMode;
      if (typeof s.diffIgnoreWhitespace === "boolean") {
        prefs.diffIgnoreWhitespace = s.diffIgnoreWhitespace;
      }
      if (AUTO_FETCH_OPTIONS.includes(s.autoFetchMinutes as AutoFetchMinutes)) {
        prefs.autoFetchMinutes = s.autoFetchMinutes as AutoFetchMinutes;
      }
      if (typeof s.fetchPrune === "boolean") prefs.fetchPrune = s.fetchPrune;
      if (typeof s.pullAutostash === "boolean") prefs.pullAutostash = s.pullAutostash;
      if (PULL_PREFS.includes(s.pullMode as PullPref)) prefs.pullMode = s.pullMode as PullPref;
      if (s.locale === "en" || s.locale === "es") prefs.locale = s.locale;
      if (THEME_CHOICES.includes(s.theme as ThemeChoice)) prefs.theme = s.theme as ThemeChoice;
      if (s.customTheme !== undefined) prefs.customTheme = sanitizeCustom(s.customTheme);
      if (typeof s.uiFontSize === "number") prefs.uiFontSize = clampUiFontSize(s.uiFontSize);
      if (isDensity(s.density)) prefs.density = s.density;
      prefs.rowHeight = normalizeRowHeight(s.rowHeight);
      if (DATE_FORMATS.includes(s.dateFormat as DateFormat)) {
        prefs.dateFormat = s.dateFormat as DateFormat;
      }
      if (typeof s.showAvatars === "boolean") prefs.showAvatars = s.showAvatars;
      if (typeof s.showSha === "boolean") prefs.showSha = s.showSha;
      if (isDiffFont(s.diffFont)) prefs.diffFont = s.diffFont;
      if (typeof s.openLastTabs === "boolean") prefs.openLastTabs = s.openLastTabs;
      if (typeof s.cloneFolder === "string") prefs.cloneFolder = s.cloneFolder.trim();
      if (CLONE_PROTOCOLS.includes(s.cloneProtocol as CloneProtocolPref)) {
        prefs.cloneProtocol = s.cloneProtocol as CloneProtocolPref;
      }
      if (typeof s.confirmDestructive === "boolean") {
        prefs.confirmDestructive = s.confirmDestructive;
      }
      if (typeof s.autoCheckUpdates === "boolean") prefs.autoCheckUpdates = s.autoCheckUpdates;
      if (typeof s.sidebarWidth === "number" && Number.isFinite(s.sidebarWidth)) {
        prefs.sidebarWidth = clampSidebarWidth(s.sidebarWidth);
      }
      if (typeof s.sidebarCollapsed === "boolean") prefs.sidebarCollapsed = s.sidebarCollapsed;
      if (typeof s.detailCollapsed === "boolean") prefs.detailCollapsed = s.detailCollapsed;
      if (isTextEncodingId(s.textEncoding)) prefs.textEncoding = s.textEncoding;
      prefs.repoEncodings = parseRepoEncodings(s.repoEncodings);
      prefs.ai = parseAiPrefs(s.ai);
      if (Array.isArray(s.identityIgnored)) {
        prefs.identityIgnored = s.identityIgnored.filter((p): p is string => typeof p === "string");
      }
      if (Array.isArray(s.paletteRecent)) {
        prefs.paletteRecent = s.paletteRecent
          .filter((p): p is string => typeof p === "string")
          .slice(0, PALETTE_RECENT_MAX);
      }
      if (Array.isArray(s.dismissedInstalls)) {
        prefs.dismissedInstalls = s.dismissedInstalls.filter(
          (p): p is string => typeof p === "string",
        );
      }
    }
  } catch {
    // Corrupt storage: use defaults.
  }
  return prefs;
}

function readLegacyTheme(): string | null {
  try {
    return globalThis.localStorage?.getItem(LEGACY_THEME_KEY) ?? null;
  } catch {
    return null;
  }
}

function read(): string | null {
  try {
    return globalThis.localStorage?.getItem(KEY) ?? null;
  } catch {
    return null;
  }
}

/** Persisted UI preferences of the detail panel and diff view. */
export const prefs = $state<Prefs>(parsePrefs(read(), readLegacyTheme()));

export function savePrefs(): void {
  try {
    globalThis.localStorage?.setItem(KEY, JSON.stringify(prefs));
  } catch {
    // Persistence is best-effort.
  }
}

/** Context lines that make a diff cover the whole file (the backend caps the total lines). */
export const FULL_CONTEXT = 1_000_000;

/** Context lines argument of a diff request: the whole file in file view, else the default. */
export function diffContextLines(): number | undefined {
  return prefs.diffMode === "file" ? FULL_CONTEXT : undefined;
}
