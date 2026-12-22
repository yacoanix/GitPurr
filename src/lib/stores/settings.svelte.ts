import { isTextEncodingId, type TextEncodingId } from "#lib/api/encoding.ts";
import { setLocale, type Locale } from "#lib/i18n/index.ts";
import { applyDensityToRows, setRowHeight } from "#lib/components/graph/rowheight.svelte.ts";
import {
  prefs,
  savePrefs,
  type AutoFetchMinutes,
  type CloneProtocolPref,
  type DateFormat,
  type DiffMode,
  type PullPref,
  type ThemeChoice,
} from "#lib/stores/prefs.svelte.ts";
import { clampUiFontSize, isDensity, isDiffFont, type Density } from "#lib/themes/appearance.ts";
import { applyAppearance, setTheme } from "#lib/themes/theme.svelte.ts";

export type SettingsSection =
  "general" | "appearance" | "theme" | "git" | "integrations" | "ai" | "about";
export const SETTINGS_SECTIONS: readonly SettingsSection[] = [
  "general",
  "appearance",
  "theme",
  "git",
  "integrations",
  "ai",
  "about",
];

interface SettingsUi {
  open: boolean;
  section: SettingsSection;
  /** The keyboard shortcuts help is showing. */
  shortcuts: boolean;
}

export const settingsUi: SettingsUi = $state({ open: false, section: "general", shortcuts: false });

export function openSettings(section?: SettingsSection): void {
  if (section) settingsUi.section = section;
  settingsUi.open = true;
}

export function closeSettings(): void {
  settingsUi.open = false;
}

export function toggleSettings(): void {
  settingsUi.open = !settingsUi.open;
}

export function openShortcuts(): void {
  settingsUi.shortcuts = true;
}

export function closeShortcuts(): void {
  settingsUi.shortcuts = false;
}

export function toggleShortcuts(): void {
  settingsUi.shortcuts = !settingsUi.shortcuts;
}

export function setAutoFetch(minutes: AutoFetchMinutes): void {
  prefs.autoFetchMinutes = minutes;
  savePrefs();
}

export function setPullPref(mode: PullPref): void {
  prefs.pullMode = mode;
  savePrefs();
}

export function setLanguage(locale: Locale): void {
  prefs.locale = locale;
  savePrefs();
  setLocale(locale);
}

export function setThemeChoice(choice: ThemeChoice): void {
  setTheme(choice);
}

export function setOpenLastTabs(value: boolean): void {
  prefs.openLastTabs = value;
  savePrefs();
}

export function setCloneFolder(folder: string): void {
  prefs.cloneFolder = folder.trim();
  savePrefs();
}

export function setCloneProtocol(protocol: CloneProtocolPref): void {
  prefs.cloneProtocol = protocol;
  savePrefs();
}

export function setConfirmDestructive(value: boolean): void {
  prefs.confirmDestructive = value;
  savePrefs();
}

export function setUiFontSize(size: number): void {
  prefs.uiFontSize = clampUiFontSize(size);
  savePrefs();
  applyAppearance();
}

export function setDensity(density: Density): void {
  if (!isDensity(density)) return;
  prefs.density = density;
  savePrefs();
  applyDensityToRows();
  applyAppearance();
}

export function setGraphRowHeight(height: number): void {
  prefs.rowHeight = setRowHeight(height);
  savePrefs();
}

export function setDateFormat(format: DateFormat): void {
  prefs.dateFormat = format;
  savePrefs();
}

export function setShowAvatars(value: boolean): void {
  prefs.showAvatars = value;
  savePrefs();
}

export function setShowSha(value: boolean): void {
  prefs.showSha = value;
  savePrefs();
}

export function setDiffFont(id: string): void {
  if (!isDiffFont(id)) return;
  prefs.diffFont = id;
  savePrefs();
  applyAppearance();
}

export function setAutoCheckUpdates(value: boolean): void {
  prefs.autoCheckUpdates = value;
  savePrefs();
}

export function setFetchPrune(value: boolean): void {
  prefs.fetchPrune = value;
  savePrefs();
}

export function setPullAutostash(value: boolean): void {
  prefs.pullAutostash = value;
  savePrefs();
}

export function setDiffMode(mode: DiffMode): void {
  prefs.diffMode = mode;
  savePrefs();
}

export function setDiffIgnoreWhitespace(value: boolean): void {
  prefs.diffIgnoreWhitespace = value;
  savePrefs();
}

export function setTextEncoding(id: TextEncodingId): void {
  if (!isTextEncodingId(id)) return;
  prefs.textEncoding = id;
  savePrefs();
}

/** Sets the encoding of one repository; `null` makes it follow the global setting again. */
export function setRepoEncoding(repoPath: string, id: TextEncodingId | null): void {
  if (id === null) {
    delete prefs.repoEncodings[repoPath];
  } else if (isTextEncodingId(id)) {
    prefs.repoEncodings[repoPath] = id;
  } else {
    return;
  }
  savePrefs();
}
