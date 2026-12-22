import { beforeEach, describe, expect, it, vi } from "vitest";

const setTheme = vi.fn();
const applyAppearance = vi.fn();
vi.mock("#lib/themes/theme.svelte.ts", () => ({
  setTheme: (t: string) => setTheme(t),
  applyAppearance: () => applyAppearance(),
}));

import { i18n } from "#lib/i18n/index.ts";
import { rowMetrics } from "#lib/components/graph/rowheight.svelte.ts";
import { parsePrefs, prefs } from "./prefs.svelte";
import {
  closeSettings,
  openSettings,
  setAutoFetch,
  setAutoCheckUpdates,
  setFetchPrune,
  setConfirmDestructive,
  setDateFormat,
  setDensity,
  setDiffFont,
  setGraphRowHeight,
  setLanguage,
  setOpenLastTabs,
  setShowAvatars,
  setShowSha,
  setUiFontSize,
  toggleShortcuts,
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

  it("persists the general toggles", () => {
    setOpenLastTabs(false);
    setConfirmDestructive(false);
    setAutoCheckUpdates(false);
    setFetchPrune(true);
    expect(stored().fetchPrune).toBe(true);
    expect(stored().openLastTabs).toBe(false);
    expect(stored().confirmDestructive).toBe(false);
    expect(stored().autoCheckUpdates).toBe(false);
  });

  it("clamps and applies the UI font size", () => {
    setUiFontSize(99);
    expect(prefs.uiFontSize).toBe(16);
    setUiFontSize(1);
    expect(stored().uiFontSize).toBe(12);
    expect(applyAppearance).toHaveBeenCalled();
  });

  it("persists the density and resizes the graph rows", () => {
    setGraphRowHeight(28);
    setDensity("compact");
    expect(stored().density).toBe("compact");
    expect(rowMetrics.height).toBe(28);
    setDensity("comfortable");
    expect(rowMetrics.height).toBe(32);
    setDensity("bogus" as never);
    expect(prefs.density).toBe("comfortable");
    expect(applyAppearance).toHaveBeenCalled();
  });

  it("persists the graph appearance options", () => {
    setGraphRowHeight(34);
    setDateFormat("absolute");
    setShowAvatars(false);
    setShowSha(false);
    setDiffFont("fira");
    setDiffFont("not-a-font");
    expect(stored()).toMatchObject({
      rowHeight: 34,
      dateFormat: "absolute",
      showAvatars: false,
      showSha: false,
      diffFont: "fira",
    });
    setGraphRowHeight(28);
  });

  it("toggles the shortcuts help", () => {
    toggleShortcuts();
    expect(settingsUi.shortcuts).toBe(true);
    toggleShortcuts();
    expect(settingsUi.shortcuts).toBe(false);
  });
});
