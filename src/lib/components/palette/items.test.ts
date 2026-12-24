import { describe, expect, it } from "vitest";
import { setLocale } from "#lib/i18n/index.ts";
import type { RefsInfo } from "#lib/api/repo.ts";
import { shortcutAvailable, type ActionEnv } from "#lib/stores/availability.ts";
import { buildItems, type PaletteSnapshot } from "./items";
import { MAX_PER_GROUP, MAX_RESULTS, moveActive, searchItems } from "./search";

const env: ActionEnv = {
  hasTab: true,
  away: false,
  welcomeOpen: false,
  browserOpen: false,
  tabCount: 2,
  busy: false,
  locked: false,
  stashCount: 1,
  hasUpstream: true,
  canUndo: true,
  canRedo: false,
};

const branch = (name: string, isHead = false) => ({
  name,
  isHead,
  upstream: null,
  ahead: 0,
  behind: 0,
  sha: "a",
});

const refs: RefsInfo = {
  local: [branch("main", true), branch("feature/x")],
  remotes: [{ remote: "origin", name: "main", fullName: "origin/main", sha: "a" }],
  tags: [{ name: "v1.0.0", sha: "b" }],
  stashes: [],
};

function snapshot(over: Partial<ActionEnv> = {}, extra: Partial<PaletteSnapshot> = {}) {
  return {
    env: { ...env, ...over },
    tabs: [
      { id: "/a", name: "a" },
      { id: "/b", name: "b" },
    ],
    activeId: "/a",
    refs,
    remoteNames: ["origin"],
    recentRepos: [
      { path: "/b", name: "b", lastOpened: 1 },
      { path: "/c", name: "c", lastOpened: 0 },
    ],
    ...extra,
  } satisfies PaletteSnapshot;
}

const ids = (s: PaletteSnapshot) => buildItems(s).map((i) => i.id);

describe("buildItems", () => {
  it("offers actions, branches, tags, repositories and settings", () => {
    const all = ids(snapshot());
    expect(all).toEqual(
      expect.arrayContaining([
        "shortcut:fetch",
        "toolbar:pull-rebase",
        "toolbar:fetch-remote:origin",
        "branch:local:feature/x",
        "branch:remote:origin/main",
        "tag:v1.0.0",
        "repo:/b",
        "repo:/c",
        "settings:git",
      ]),
    );
    expect(new Set(all).size).toBe(all.length);
    // The checked-out branch and the active tab lead nowhere.
    expect(all).not.toContain("branch:local:main");
    expect(all).not.toContain("repo:/a");
  });

  it("never offers destructive actions", () => {
    const all = ids(snapshot()).join(" ");
    expect(all).not.toMatch(/force|delete|reset|discard|drop|remove/i);
  });

  it("drops what a locked repository cannot do", () => {
    const all = ids(snapshot({ locked: true }));
    for (const id of [
      "shortcut:pull",
      "shortcut:undo",
      "toolbar:pull-merge",
      "branch:local:feature/x",
    ])
      expect(all).not.toContain(id);
    expect(all).toContain("shortcut:fetch");
    expect(all).toContain("tag:v1.0.0");
  });

  it("drops network actions while busy", () => {
    const all = ids(snapshot({ busy: true, locked: true }));
    for (const id of ["shortcut:fetch", "shortcut:push", "toolbar:fetch-prune"])
      expect(all).not.toContain(id);
  });

  it("only offers what works without a repository", () => {
    const all = ids(
      snapshot({ hasTab: false, tabCount: 0 }, { tabs: [], activeId: null, refs: null }),
    );
    expect(all.filter((id) => id.startsWith("shortcut:"))).toEqual([
      "shortcut:openRepo",
      "shortcut:cloneRepo",
      "shortcut:newRepo",
      "shortcut:remoteRepos",
      "shortcut:settings",
      "shortcut:shortcuts",
    ]);
    expect(all.some((id) => /^(toolbar|branch|tag):/.test(id))).toBe(false);
  });

  it("hides refs behind a full-window view but keeps the active tab reachable", () => {
    const all = ids(snapshot({ away: true, welcomeOpen: true }));
    expect(all.some((id) => /^(toolbar|branch|tag):/.test(id))).toBe(false);
    expect(all).toContain("repo:/a");
    expect(all).not.toContain("shortcut:newTab");
  });

  it("follows stash and undo state", () => {
    expect(ids(snapshot({ stashCount: 0 }))).not.toContain("shortcut:popStash");
    expect(ids(snapshot())).not.toContain("shortcut:redo");
    expect(shortcutAvailable("redo", { ...env, canRedo: true })).toBe(true);
  });
});

describe("searchItems", () => {
  setLocale("en");
  const items = buildItems(snapshot());

  it("shows recent commands first, then the actions, when the query is empty", () => {
    const results = searchItems(items, "", ["tag:v1.0.0", "shortcut:push", "gone"]);
    expect(results.sections.map((s) => s.group)).toEqual(["recent", "actions"]);
    expect(results.rows.slice(0, 3).map((r) => r.item.id)).toEqual([
      "tag:v1.0.0",
      "shortcut:push",
      "shortcut:fetch",
    ]);
    expect(results.rows.filter((r) => r.item.id === "shortcut:push")).toHaveLength(1);
    expect(results.rows.map((r) => r.index)).toEqual(results.rows.map((_, i) => i));
  });

  it("orders groups by their best hit and finds settings by section keyword", () => {
    const results = searchItems(items, "origin/main");
    expect(results.rows[0].item.id).toBe("branch:remote:origin/main");
    expect(searchItems(items, "settings").sections[0].group).toBe("actions");
    const found = searchItems(items, "settings").rows.map((r) => r.item.id);
    expect(found).toContain("settings:git");
  });

  it("caps thousands of branches", () => {
    const many = { ...refs, local: Array.from({ length: 5000 }, (_, i) => branch(`topic-${i}`)) };
    const results = searchItems(buildItems(snapshot({}, { refs: many })), "topic");
    expect(results.rows).toHaveLength(MAX_PER_GROUP);
    expect(results.rows.length).toBeLessThanOrEqual(MAX_RESULTS);
    expect(results.hidden).toBe(5000 - MAX_PER_GROUP);
  });

  it("wraps keyboard navigation", () => {
    expect(moveActive("ArrowDown", 2, 3)).toBe(0);
    expect(moveActive("ArrowUp", 0, 3)).toBe(2);
    expect(moveActive("End", 0, 3)).toBe(2);
    expect(moveActive("Home", 2, 3)).toBe(0);
    expect(moveActive("a", 0, 3)).toBeNull();
    expect(moveActive("ArrowDown", 0, 0)).toBeNull();
  });
});
