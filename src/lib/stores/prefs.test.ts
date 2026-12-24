import { beforeEach, describe, expect, it, vi } from "vitest";
import { defaultAiPrefs } from "./ai";
import { defaultCustom } from "#lib/themes/custom.ts";
import { clampDetailWidth, clampSidebarWidth, parsePrefs, prefs, savePrefs } from "./prefs.svelte";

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
    expect(parsePrefs('{"detailWidth":420,"fileView":"tree","diffMode":"split"}')).toMatchObject({
      detailWidth: 420,
      fileView: "tree",
      diffMode: "split",
      autoFetchMinutes: 10,
      pullMode: "config",
      locale: null,
    });
    expect(parsePrefs('{"detailWidth":"x","fileView":"nope"}')).toMatchObject({
      detailWidth: 360,
      fileView: "list",
      diffMode: "unified",
    });
    expect(parsePrefs("not json").fileView).toBe("list");
    expect(parsePrefs(null).detailWidth).toBe(360);
  });

  it("parses the diff preferences", () => {
    expect(parsePrefs(null).diffIgnoreWhitespace).toBe(false);
    expect(parsePrefs('{"diffIgnoreWhitespace":true}').diffIgnoreWhitespace).toBe(true);
    expect(parsePrefs('{"diffIgnoreWhitespace":"yes"}').diffIgnoreWhitespace).toBe(false);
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

  it("fills the new settings with defaults when migrating the old prefs shape", () => {
    const old =
      '{"detailWidth":400,"fileView":"tree","diffMode":"split","autoFetchMinutes":5,"pullMode":"rebase","locale":"es"}';
    expect(parsePrefs(old)).toEqual({
      detailWidth: 400,
      fileView: "tree",
      diffMode: "split",
      diffIgnoreWhitespace: false,
      autoFetchMinutes: 5,
      fetchPrune: false,
      pullMode: "rebase",
      pullAutostash: true,
      locale: "es",
      theme: "dark",
      customTheme: defaultCustom("dark"),
      uiFontSize: 14,
      density: "comfortable",
      rowHeight: 28,
      dateFormat: "relative",
      showAvatars: true,
      showSha: true,
      diffFont: "default",
      openLastTabs: true,
      cloneFolder: "",
      cloneProtocol: "https",
      confirmDestructive: true,
      autoCheckUpdates: true,
      sidebarWidth: 240,
      sidebarCollapsed: false,
      detailCollapsed: false,
      textEncoding: "auto",
      repoEncodings: {},
      ai: defaultAiPrefs(),
      dismissedInstalls: [],
      identityIgnored: [],
      paletteRecent: [],
    });
  });

  it("keeps only string paths of the ignored identity notices", () => {
    expect(parsePrefs('{"identityIgnored":["/a",4,null,"/b"]}').identityIgnored).toEqual([
      "/a",
      "/b",
    ]);
    expect(parsePrefs('{"identityIgnored":"/a"}').identityIgnored).toEqual([]);
  });

  it("keeps the ignored identity notices across a save and reload", () => {
    const saved = JSON.stringify({ ...parsePrefs(null), identityIgnored: ["/a", 4] });
    expect(parsePrefs(saved).identityIgnored).toEqual(["/a"]);
  });

  it("validates the clone settings", () => {
    const p = parsePrefs('{"cloneFolder":"  /home/me/code ","cloneProtocol":"ssh"}');
    expect(p.cloneFolder).toBe("/home/me/code");
    expect(p.cloneProtocol).toBe("ssh");
    const bad = parsePrefs('{"cloneFolder":4,"cloneProtocol":"ftp"}');
    expect(bad.cloneFolder).toBe("");
    expect(bad.cloneProtocol).toBe("https");
  });

  it("migrates the legacy theme key", () => {
    expect(parsePrefs(null, "light").theme).toBe("light");
    expect(parsePrefs("{}", "bogus").theme).toBe("dark");
    expect(parsePrefs('{"theme":"system"}', "light").theme).toBe("system");
  });

  it("validates the appearance settings", () => {
    const p = parsePrefs(
      '{"uiFontSize":40,"density":"tiny","rowHeight":31,"dateFormat":"x","diffFont":"nope","sidebarWidth":9999,"customTheme":{"base":"light","accent":"bad"}}',
    );
    expect(p.uiFontSize).toBe(16);
    expect(p.rowHeight).toBe(28);
    expect(p.density).toBe("comfortable");
    expect(parsePrefs('{"density":"compact"}').density).toBe("compact");
    expect(p.dateFormat).toBe("relative");
    expect(p.diffFont).toBe("default");
    expect(p.sidebarWidth).toBe(420);
    expect(p.customTheme).toEqual(defaultCustom("light"));
  });

  it("clamps the sidebar width between 180 and 420", () => {
    expect(clampSidebarWidth(10)).toBe(180);
    expect(clampSidebarWidth(300)).toBe(300);
    expect(clampSidebarWidth(1000)).toBe(420);
  });
});
