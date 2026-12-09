import { beforeEach, describe, expect, it, vi } from "vitest";

const setTheme = vi.fn();
vi.mock("$lib/themes/theme.svelte", () => ({ setTheme: (t: string) => setTheme(t) }));

import { i18n } from "$lib/i18n";
import { parsePrefs, prefs } from "./prefs.svelte";
import {
  closeSettings,
  openSettings,
  setAutoFetch,
  setLanguage,
  setPullPref,
  setThemeChoice,
  settingsUi,
} from "./settings.svelte";

const stored = () => parsePrefs(globalThis.localStorage.getItem("gitpurr.prefs"));

function memoryStorage(): Storage {
  const data = new Map<string, string>();
  return {
    get length() {
      return data.size;
    },
    clear: () => data.clear(),
    getItem: (k) => data.get(k) ?? null,
    key: (i) => [...data.keys()][i] ?? null,
    removeItem: (k) => void data.delete(k),
    setItem: (k, v) => void data.set(k, String(v)),
  };
}

beforeEach(() => {
  vi.stubGlobal("localStorage", memoryStorage());
  setTheme.mockClear();
  settingsUi.open = false;
});

describe("settings", () => {
  it("opens and closes the dialog", () => {
    openSettings();
    expect(settingsUi.open).toBe(true);
    closeSettings();
    expect(settingsUi.open).toBe(false);
  });

  it("persists the auto-fetch interval", () => {
    setAutoFetch(30);
    expect(prefs.autoFetchMinutes).toBe(30);
    expect(stored().autoFetchMinutes).toBe(30);
    setAutoFetch(0);
    expect(stored().autoFetchMinutes).toBe(0);
  });

  it("persists the default pull mode", () => {
    setPullPref("rebase");
    expect(stored().pullMode).toBe("rebase");
    setPullPref("config");
    expect(stored().pullMode).toBe("config");
  });

  it("persists the language and switches it right away", () => {
    setLanguage("es");
    expect(stored().locale).toBe("es");
    expect(i18n.locale).toBe("es");
    setLanguage("en");
    expect(i18n.locale).toBe("en");
  });

  it("delegates the theme to the theme store", () => {
    setThemeChoice("light");
    expect(setTheme).toHaveBeenCalledWith("light");
  });
});
