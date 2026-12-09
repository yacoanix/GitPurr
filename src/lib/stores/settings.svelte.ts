import { setLocale, type Locale } from "$lib/i18n";
import { prefs, savePrefs, type AutoFetchMinutes, type PullPref } from "$lib/stores/prefs.svelte";
import { setTheme, type Theme } from "$lib/themes/theme.svelte";

interface SettingsUi {
  open: boolean;
}

export const settingsUi: SettingsUi = $state({ open: false });

export function openSettings(): void {
  settingsUi.open = true;
}

export function closeSettings(): void {
  settingsUi.open = false;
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

export function setThemeChoice(theme: Theme): void {
  setTheme(theme);
}
