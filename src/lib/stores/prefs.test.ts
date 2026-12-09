import { beforeEach, describe, expect, it, vi } from "vitest";
import { clampDetailWidth, parsePrefs, prefs, savePrefs } from "./prefs.svelte";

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
});

describe("prefs", () => {
  it("clamps the detail width between 280 and half of the window", () => {
    expect(clampDetailWidth(100, 1400)).toBe(280);
    expect(clampDetailWidth(500, 1400)).toBe(500);
    expect(clampDetailWidth(2000, 1400)).toBe(700);
    expect(clampDetailWidth(2000, 400)).toBe(280);
  });

  it("parses valid values and ignores invalid ones", () => {
    expect(parsePrefs('{"detailWidth":420,"fileView":"tree","diffMode":"split"}')).toEqual({
      detailWidth: 420,
      fileView: "tree",
      diffMode: "split",
      autoFetchMinutes: 10,
      pullMode: "config",
      locale: null,
    });
    expect(parsePrefs('{"detailWidth":"x","fileView":"nope"}')).toEqual({
      detailWidth: 360,
      fileView: "list",
      diffMode: "unified",
      autoFetchMinutes: 10,
      pullMode: "config",
      locale: null,
    });
    expect(parsePrefs("not json").fileView).toBe("list");
    expect(parsePrefs(null).detailWidth).toBe(360);
  });

  it("parses the network and language settings", () => {
    const p = parsePrefs('{"autoFetchMinutes":0,"pullMode":"rebase","locale":"es"}');
    expect(p.autoFetchMinutes).toBe(0);
    expect(p.pullMode).toBe("rebase");
    expect(p.locale).toBe("es");
  });

  it("falls back to defaults for invalid network settings", () => {
    const p = parsePrefs('{"autoFetchMinutes":7,"pullMode":"squash","locale":"fr"}');
    expect(p.autoFetchMinutes).toBe(10);
    expect(p.pullMode).toBe("config");
    expect(p.locale).toBeNull();
  });

  it("persists settings through savePrefs", () => {
    prefs.autoFetchMinutes = 30;
    prefs.pullMode = "merge";
    prefs.locale = "es";
    savePrefs();
    const stored = globalThis.localStorage.getItem("gitpurr.prefs");
    expect(parsePrefs(stored)).toMatchObject({
      autoFetchMinutes: 30,
      pullMode: "merge",
      locale: "es",
    });
  });
});
