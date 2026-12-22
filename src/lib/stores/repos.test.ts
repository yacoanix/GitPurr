import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RefsInfo, RepoInfo } from "#lib/api/repo.ts";

vi.mock("#lib/api/repo.ts", () => ({
  openRepository: vi.fn(),
  listRefs: vi.fn(),
  getLaunchPaths: vi.fn(),
  errorMessage: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

vi.mock("#lib/api/status.ts", () => ({
  watchRepo: vi.fn(async () => {}),
  unwatchRepo: vi.fn(async () => {}),
}));

vi.mock("#lib/api/graph.ts", () => ({
  unloadGraph: vi.fn(),
}));

import * as api from "#lib/api/repo.ts";
import { prefs } from "./prefs.svelte";
import * as graphApi from "#lib/api/graph.ts";
import {
  STORAGE_KEY,
  activate,
  activeTab,
  closeOthers,
  closeTab,
  closeToRight,
  hideBrowser,
  isWelcomeView,
  moveTab,
  openLaunchPaths,
  openPaths,
  openRepo,
  refreshRefs,
  showBrowser,
  repos,
  resetRepos,
  restoreTabs,
  showWelcome,
} from "./repos.svelte";

const info = (path: string): RepoInfo => ({
  path,
  name: path.split("/").pop() ?? path,
  head: "main",
  headSha: "abc",
  isDetached: false,
});
const emptyRefs: RefsInfo = { local: [], remotes: [], tags: [], stashes: [] };

const store = new Map<string, string>();

beforeEach(() => {
  store.clear();
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => void store.set(k, v),
    removeItem: (k: string) => void store.delete(k),
  });
  resetRepos();
  vi.mocked(api.openRepository).mockReset();
  vi.mocked(graphApi.unloadGraph).mockReset().mockResolvedValue(undefined);
  vi.mocked(api.listRefs).mockReset().mockResolvedValue(emptyRefs);
  vi.mocked(api.openRepository).mockImplementation(async (p) => info(p));
});

describe("repos store", () => {
  it("opens a repo, activates it and loads refs", async () => {
    await openRepo("/a");
    expect(repos.tabs).toHaveLength(1);
    expect(repos.activeId).toBe("/a");
    await vi.waitFor(() => expect(activeTab()?.refs).toEqual(emptyRefs));
  });

  it("activates instead of duplicating an already open repo", async () => {
    await openRepo("/a");
    await openRepo("/b");
    await openRepo("/a");
    expect(repos.tabs.map((t) => t.id)).toEqual(["/a", "/b"]);
    expect(repos.activeId).toBe("/a");
  });

  it("deduplicates when a subdirectory resolves to the same root", async () => {
    vi.mocked(api.openRepository).mockResolvedValue(info("/a"));
    await openRepo("/a/sub");
    await openRepo("/a");
    expect(repos.tabs).toHaveLength(1);
  });

  it("reports open errors and leaves tabs untouched", async () => {
    vi.mocked(api.openRepository).mockRejectedValue(new Error("not a git repository"));
    expect(await openRepo("/x")).toBeNull();
    expect(repos.tabs).toHaveLength(0);
    expect(repos.error).toContain("not a git repository");
  });

  it("closing the active tab activates a neighbour", async () => {
    await openRepo("/a");
    await openRepo("/b");
    await openRepo("/c");
    activate("/b");
    closeTab("/b");
    expect(repos.activeId).toBe("/c");
    closeTab("/c");
    expect(repos.activeId).toBe("/a");
    closeTab("/a");
    expect(repos.activeId).toBeNull();
  });

  it("closing a background tab keeps the active one", async () => {
    await openRepo("/a");
    await openRepo("/b");
    closeTab("/a");
    expect(repos.activeId).toBe("/b");
  });

  it("showWelcome is cleared when a tab is activated", async () => {
    await openRepo("/a");
    showWelcome();
    expect(repos.welcomeOpen).toBe(true);
    activate("/a");
    expect(repos.welcomeOpen).toBe(false);
  });

  it("the repository browser replaces the tab until a tab is activated", async () => {
    await openRepo("/a");
    expect(isWelcomeView()).toBe(false);
    showBrowser();
    expect(repos.browserOpen).toBe(true);
    expect(isWelcomeView()).toBe(true);
    showWelcome();
    expect(repos.browserOpen).toBe(false);
    showBrowser();
    expect(repos.welcomeOpen).toBe(false);
    activate("/a");
    expect(repos.browserOpen).toBe(false);
    showBrowser();
    hideBrowser();
    expect(isWelcomeView()).toBe(false);
  });

  it("persists tabs and restores them, skipping failures", async () => {
    await openRepo("/a");
    await openRepo("/b");
    await openRepo("/c");
    activate("/b");
    expect(JSON.parse(store.get(STORAGE_KEY)!)).toEqual({
      paths: ["/a", "/b", "/c"],
      active: "/b",
    });

    resetRepos();
    vi.mocked(api.openRepository).mockImplementation(async (p) => {
      if (p === "/a") throw new Error("gone");
      return info(p);
    });
    await restoreTabs();
    expect(repos.tabs.map((t) => t.id)).toEqual(["/b", "/c"]);
    expect(repos.activeId).toBe("/b");
    expect(repos.error).toBeNull();
  });

  it("refreshRefs updates refs and head info", async () => {
    await openRepo("/a");
    const refs: RefsInfo = { ...emptyRefs, tags: [{ name: "v1", sha: "x" }] };
    vi.mocked(api.listRefs).mockResolvedValue(refs);
    vi.mocked(api.openRepository).mockResolvedValue({ ...info("/a"), head: "dev" });
    await refreshRefs("/a");
    expect(activeTab()?.refs).toEqual(refs);
    expect(activeTab()?.info.head).toBe("dev");
  });

  it("coalesces overlapping refreshRefs calls into one trailing reload", async () => {
    await openRepo("/a");
    vi.mocked(api.openRepository).mockClear();
    vi.mocked(api.listRefs).mockClear();
    vi.mocked(api.openRepository).mockResolvedValue(info("/a"));
    vi.mocked(api.listRefs).mockResolvedValue(emptyRefs);
    await Promise.all([refreshRefs("/a"), refreshRefs("/a"), refreshRefs("/a")]);
    expect(api.openRepository).toHaveBeenCalledTimes(2);
    expect(api.listRefs).toHaveBeenCalledTimes(2);
  });
});

describe("graph cache", () => {
  it("unloads the cached graph when a tab closes", async () => {
    await openRepo("/a");
    closeTab("/a");
    expect(graphApi.unloadGraph).toHaveBeenCalledWith("/a");
  });

  it("ignores unload failures", async () => {
    vi.mocked(graphApi.unloadGraph).mockRejectedValue(new Error("boom"));
    await openRepo("/a");
    expect(() => closeTab("/a")).not.toThrow();
    await Promise.resolve();
    expect(repos.tabs).toHaveLength(0);
  });
});

describe("file watcher", () => {
  it("watches opened repositories and stops when the tab closes", async () => {
    const status = await import("#lib/api/status.ts");
    vi.mocked(status.watchRepo).mockClear();
    vi.mocked(status.unwatchRepo).mockClear();
    await openRepo("/w");
    expect(status.watchRepo).toHaveBeenCalledWith("/w");
    closeTab("/w");
    expect(status.unwatchRepo).toHaveBeenCalledWith("/w");
  });
});

describe("launch paths", () => {
  it("opens every launch path and activates the last one", async () => {
    vi.mocked(api.getLaunchPaths).mockResolvedValue(["/a", "/b"]);
    await openLaunchPaths();
    expect(repos.tabs.map((tab) => tab.id)).toEqual(["/a", "/b"]);
    expect(repos.activeId).toBe("/b");
  });

  it("does nothing without launch paths or when the call fails", async () => {
    vi.mocked(api.getLaunchPaths).mockResolvedValue([]);
    await openLaunchPaths();
    vi.mocked(api.getLaunchPaths).mockRejectedValue(new Error("no tauri"));
    await expect(openLaunchPaths()).resolves.toBeUndefined();
    expect(repos.tabs).toHaveLength(0);
  });

  it("reports a bad path but keeps opening the rest", async () => {
    vi.mocked(api.openRepository).mockImplementation(async (p) => {
      if (p === "/bad") throw new Error("not a git repository");
      return info(p);
    });
    await openPaths(["/bad", "/ok"]);
    expect(repos.tabs.map((tab) => tab.id)).toEqual(["/ok"]);
  });
});

describe("tab management", () => {
  async function openThree() {
    await openRepo("/a");
    await openRepo("/b");
    await openRepo("/c");
  }

  it("moves tabs and persists the order", async () => {
    await openThree();
    moveTab("/c", 0);
    expect(repos.tabs.map((t) => t.id)).toEqual(["/c", "/a", "/b"]);
    expect(JSON.parse(store.get(STORAGE_KEY) ?? "{}").paths).toEqual(["/c", "/a", "/b"]);
  });

  it("closes the other tabs or those to the right", async () => {
    await openThree();
    closeToRight("/a");
    expect(repos.tabs.map((t) => t.id)).toEqual(["/a"]);
    await openThree();
    closeOthers("/b");
    expect(repos.tabs.map((t) => t.id)).toEqual(["/b"]);
    expect(repos.activeId).toBe("/b");
  });

  it("knows when the welcome view shows", async () => {
    expect(isWelcomeView()).toBe(true);
    await openRepo("/a");
    expect(isWelcomeView()).toBe(false);
    showWelcome();
    expect(isWelcomeView()).toBe(true);
  });

  it("skips restoring tabs when the preference is off", async () => {
    store.set(STORAGE_KEY, JSON.stringify({ paths: ["/a"], active: "/a" }));
    prefs.openLastTabs = false;
    await restoreTabs();
    expect(repos.tabs).toHaveLength(0);
    prefs.openLastTabs = true;
    await restoreTabs();
    expect(repos.tabs).toHaveLength(1);
  });
});
