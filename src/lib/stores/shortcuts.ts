import type { MessageKey } from "#lib/i18n/index.ts";

export type Platform = "mac" | "other";
export type ShortcutGroup = "general" | "navigation" | "repository" | "view";

export type ShortcutId =
  | "openRepo"
  | "cloneRepo"
  | "newRepo"
  | "remoteRepos"
  | "goHead"
  | "goTo"
  | "fileHistory"
  | "newTab"
  | "closeTab"
  | "nextTab"
  | "prevTab"
  | "goTab"
  | "refresh"
  | "fetch"
  | "pull"
  | "push"
  | "newBranch"
  | "stash"
  | "popStash"
  | "undo"
  | "redo"
  | "search"
  | "toggleSidebar"
  | "toggleDetail"
  | "settings"
  | "shortcuts"
  | "escape"
  | "commandPalette";

export interface Shortcut {
  id: ShortcutId;
  group: ShortcutGroup;
  /** Combos such as `Mod+Shift+F`; `Mod` is Ctrl (Cmd on macOS). */
  combos: string[];
  label: MessageKey;
  /** Fires even while typing in an input. */
  allowInInput?: boolean;
  /** Handled by the component that owns it: only listed in the help and tooltips. */
  external?: boolean;
  /** Replaces the combos in the help list (e.g. `Mod+1…9`). */
  display?: string;
}

export const SHORTCUT_GROUPS: readonly ShortcutGroup[] = [
  "general",
  "navigation",
  "repository",
  "view",
];

export const SHORTCUTS: readonly Shortcut[] = [
  {
    id: "commandPalette",
    group: "general",
    combos: ["Mod+K", "Mod+P"],
    label: "shortcut.commandPalette",
    allowInInput: true,
  },
  { id: "openRepo", group: "general", combos: ["Mod+O"], label: "shortcut.openRepo" },
  { id: "cloneRepo", group: "general", combos: ["Mod+Shift+C"], label: "shortcut.cloneRepo" },
  { id: "newRepo", group: "general", combos: ["Mod+Shift+N"], label: "shortcut.newRepo" },
  {
    id: "remoteRepos",
    group: "general",
    combos: ["Mod+Shift+E"],
    label: "shortcut.remoteRepos",
  },
  {
    id: "refresh",
    group: "general",
    combos: ["F5", "Mod+R"],
    label: "shortcut.refresh",
    allowInInput: true,
  },
  {
    id: "settings",
    group: "general",
    combos: ["Mod+,"],
    label: "shortcut.settings",
    allowInInput: true,
  },
  {
    id: "shortcuts",
    group: "general",
    combos: ["Mod+/", "?"],
    label: "shortcut.shortcuts",
    allowInInput: true,
  },
  { id: "escape", group: "general", combos: ["Escape"], label: "shortcut.escape", external: true },
  { id: "newTab", group: "navigation", combos: ["Mod+T"], label: "shortcut.newTab" },
  { id: "closeTab", group: "navigation", combos: ["Mod+W"], label: "shortcut.closeTab" },
  { id: "nextTab", group: "navigation", combos: ["Mod+Tab"], label: "shortcut.nextTab" },
  { id: "prevTab", group: "navigation", combos: ["Mod+Shift+Tab"], label: "shortcut.prevTab" },
  {
    id: "goTab",
    group: "navigation",
    combos: ["Mod+1", "Mod+2", "Mod+3", "Mod+4", "Mod+5", "Mod+6", "Mod+7", "Mod+8", "Mod+9"],
    label: "shortcut.goTab",
    display: "Mod+1…9",
  },
  {
    id: "search",
    group: "navigation",
    combos: ["Mod+F"],
    label: "shortcut.search",
    external: true,
  },
  {
    id: "goHead",
    group: "navigation",
    combos: ["Mod+Shift+H"],
    label: "shortcut.goHead",
  },
  {
    id: "goTo",
    group: "navigation",
    combos: ["Mod+G"],
    label: "shortcut.goTo",
    allowInInput: true,
  },
  {
    id: "fileHistory",
    group: "navigation",
    combos: ["Mod+Shift+K"],
    label: "shortcut.fileHistory",
  },
  { id: "fetch", group: "repository", combos: ["Mod+Shift+F"], label: "shortcut.fetch" },
  { id: "pull", group: "repository", combos: ["Mod+Shift+L"], label: "shortcut.pull" },
  { id: "push", group: "repository", combos: ["Mod+Shift+P"], label: "shortcut.push" },
  { id: "newBranch", group: "repository", combos: ["Mod+Shift+B"], label: "shortcut.newBranch" },
  { id: "stash", group: "repository", combos: ["Mod+Shift+S"], label: "shortcut.stash" },
  { id: "popStash", group: "repository", combos: ["Mod+Shift+O"], label: "shortcut.popStash" },
  { id: "undo", group: "repository", combos: ["Mod+Z"], label: "shortcut.undo" },
  { id: "redo", group: "repository", combos: ["Mod+Shift+Z", "Mod+Y"], label: "shortcut.redo" },
  { id: "toggleSidebar", group: "view", combos: ["Mod+B"], label: "shortcut.toggleSidebar" },
  { id: "toggleDetail", group: "view", combos: ["Mod+J"], label: "shortcut.toggleDetail" },
];

export interface ParsedCombo {
  mod: boolean;
  shift: boolean;
  alt: boolean;
  /** Lowercased `KeyboardEvent.key`. */
  key: string;
}

/** Keys that are typed with Shift on common layouts; Shift is then not compared. */
const SHIFT_IMPLIED = new Set(["?"]);

export function parseCombo(combo: string): ParsedCombo {
  const parts = combo.split("+");
  // A trailing "+" key ("Mod++") yields an empty last part.
  const key = (parts.pop() || "+").toLowerCase();
  const mods = new Set(parts.map((p) => p.toLowerCase()));
  return {
    mod: mods.has("mod") || mods.has("ctrl"),
    shift: mods.has("shift"),
    alt: mods.has("alt"),
    key: key === "esc" ? "escape" : key,
  };
}

/** The subset of `KeyboardEvent` the matcher reads. */
export interface KeyLike {
  key: string;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
}

export function detectPlatform(
  nav: { platform?: string; userAgent?: string } | undefined,
): Platform {
  const id = `${nav?.platform ?? ""} ${nav?.userAgent ?? ""}`;
  return /mac|iphone|ipad/i.test(id) ? "mac" : "other";
}

let platform: Platform = detectPlatform(globalThis.navigator);

export function currentPlatform(): Platform {
  return platform;
}

/** Test hook: forces the platform used for matching and labels. */
export function setPlatform(next: Platform): void {
  platform = next;
}

export function matchesCombo(event: KeyLike, combo: string, on: Platform = platform): boolean {
  const c = parseCombo(combo);
  const modDown = on === "mac" ? event.metaKey : event.ctrlKey;
  // The "other" modifier (Ctrl on mac, Meta elsewhere) must not be pressed.
  const strayDown = on === "mac" ? event.ctrlKey : event.metaKey;
  if (strayDown || modDown !== c.mod || event.altKey !== c.alt) return false;
  if (!SHIFT_IMPLIED.has(c.key) && event.shiftKey !== c.shift) return false;
  return event.key.toLowerCase() === c.key;
}

/** True when keystrokes go to a text field and plain shortcuts must stay out of the way. */
export function isTypingTarget(
  target: { tagName?: string; isContentEditable?: boolean; type?: string } | null | undefined,
): boolean {
  if (!target) return false;
  if (target.isContentEditable) return true;
  const tag = target.tagName?.toUpperCase();
  if (tag === "TEXTAREA" || tag === "SELECT") return true;
  if (tag === "INPUT") {
    const type = (target.type ?? "text").toLowerCase();
    return !["checkbox", "radio", "button", "submit", "range", "color"].includes(type);
  }
  return false;
}

/** Combos that cannot be typed as text: those with Ctrl/Cmd, and function keys. */
function typingSafe(combo: string): boolean {
  const c = parseCombo(combo);
  return c.mod || /^f\d+$/.test(c.key);
}

export interface Match {
  shortcut: Shortcut;
  combo: string;
}

/** The shortcut triggered by a key event, honoring the typing rules. */
export function resolveShortcut(
  event: KeyLike,
  typing: boolean,
  on: Platform = platform,
): Match | null {
  for (const shortcut of SHORTCUTS) {
    if (shortcut.external) continue;
    if (typing && !shortcut.allowInInput) continue;
    const combo = shortcut.combos.find(
      (c) => (!typing || typingSafe(c)) && matchesCombo(event, c, on),
    );
    if (combo) return { shortcut, combo };
  }
  return null;
}

/** Digit of a `Mod+N` combo (1 to 9). */
export function tabDigit(combo: string): number {
  return Number(parseCombo(combo).key);
}

/** Key caps of a combo: `["Ctrl", "Shift", "F"]` (`["⌘", "⇧", "F"]` on macOS). */
export function keyCaps(combo: string, on: Platform = platform): string[] {
  const c = parseCombo(combo);
  const caps: string[] = [];
  if (c.mod) caps.push(on === "mac" ? "⌘" : "Ctrl");
  if (c.alt) caps.push(on === "mac" ? "⌥" : "Alt");
  if (c.shift) caps.push(on === "mac" ? "⇧" : "Shift");
  const named: Record<string, string> = { escape: "Esc", tab: "Tab" };
  const rest = combo.split("+").pop() ?? "";
  caps.push(named[c.key] ?? (c.key.length === 1 ? c.key.toUpperCase() : rest || c.key));
  return caps;
}

function joinCaps(caps: string[], on: Platform): string {
  return on === "mac" ? caps.join("") : caps.join("+");
}

/** Display text of a combo, e.g. `Ctrl+Shift+F`. */
export function formatCombo(combo: string, on: Platform = platform): string {
  // "Mod+1…9" style display strings keep their ellipsis.
  if (combo.includes("…")) {
    const [head, tail] = combo.split("…");
    return `${joinCaps(keyCaps(head, on), on)}…${tail}`;
  }
  return joinCaps(keyCaps(combo, on), on);
}

export function shortcutById(id: ShortcutId): Shortcut {
  const found = SHORTCUTS.find((s) => s.id === id);
  if (!found) throw new Error(`unknown shortcut ${id}`);
  return found;
}

/** Hint text of a shortcut (first combo), e.g. `Ctrl+Shift+F`. */
export function shortcutHint(id: ShortcutId, on: Platform = platform): string {
  return formatCombo(shortcutById(id).combos[0], on);
}

/** `Label (Ctrl+Shift+F)` for tooltips. */
export function withHint(label: string, id: ShortcutId, on: Platform = platform): string {
  return `${label} (${shortcutHint(id, on)})`;
}

export function shortcutsByGroup(group: ShortcutGroup): Shortcut[] {
  return SHORTCUTS.filter((s) => s.group === group);
}
