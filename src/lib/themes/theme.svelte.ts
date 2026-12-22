import { prefs, savePrefs, type ThemeChoice } from "#lib/stores/prefs.svelte.ts";
import { diffFontStack, clampUiFontSize, densityFontBump, UI_FONT_DEFAULT } from "./appearance";
import { customVars, type CustomTheme } from "./custom";

export type Theme = ThemeChoice;

let resolved = $state<"dark" | "light">("dark");
/** Bumped whenever colors change, so canvas code re-reads the palette. */
let version = $state(0);
let customKeys: string[] = [];
let mediaListener: (() => void) | null = null;

export const theme = {
  /** The chosen theme (dark, light, system or custom). */
  get current(): ThemeChoice {
    return prefs.theme;
  },
  /** The base actually showing: dark or light. */
  get resolved(): "dark" | "light" {
    return resolved;
  },
  get version(): number {
    return version;
  },
};

function systemPrefersDark(): boolean {
  return globalThis.matchMedia?.("(prefers-color-scheme: dark)").matches ?? true;
}

function clearCustomVars(root: HTMLElement): void {
  for (const key of customKeys) root.style.removeProperty(key);
  customKeys = [];
}

/** Writes the theme to `<html>`: `data-theme`, `data-base` and the custom CSS variables. */
function apply(): void {
  const root = document.documentElement;
  clearCustomVars(root);
  const choice = prefs.theme;
  if (choice === "custom") {
    const custom: CustomTheme = prefs.customTheme;
    resolved = custom.base;
    root.dataset.theme = "custom";
    root.dataset.base = custom.base;
    for (const [key, value] of Object.entries(customVars(custom))) {
      root.style.setProperty(key, value);
      customKeys.push(key);
    }
  } else {
    resolved = choice === "system" ? (systemPrefersDark() ? "dark" : "light") : choice;
    root.dataset.theme = resolved;
    delete root.dataset.base;
  }
  version++;
}

/** Applies UI font size and diff font from the preferences. */
export function applyAppearance(): void {
  const root = document.documentElement;
  const size =
    clampUiFontSize(prefs.uiFontSize ?? UI_FONT_DEFAULT) + densityFontBump(prefs.density);
  root.dataset.density = prefs.density;
  root.style.setProperty("--ui-font-size", `${size}px`);
  root.style.setProperty("--ui-scale", String(size / UI_FONT_DEFAULT));
  root.style.setProperty("--diff-font", diffFontStack(prefs.diffFont));
}

export function initTheme(): void {
  apply();
  applyAppearance();
  const media = globalThis.matchMedia?.("(prefers-color-scheme: dark)");
  if (media && !mediaListener) {
    mediaListener = () => {
      if (prefs.theme === "system") apply();
    };
    media.addEventListener("change", mediaListener);
  }
}

/** Applies and remembers a theme chosen in the settings. */
export function setTheme(next: ThemeChoice): void {
  prefs.theme = next;
  savePrefs();
  apply();
}

/** Applies the (edited) custom theme; persists it when `save` is true. */
export function updateCustomTheme(next: CustomTheme, save = true): void {
  prefs.customTheme = next;
  if (save) savePrefs();
  if (prefs.theme === "custom") apply();
}
