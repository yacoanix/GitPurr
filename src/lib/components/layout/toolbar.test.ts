import { beforeEach, describe, expect, it } from "vitest";
import type { RefsInfo } from "#lib/api/repo.ts";
import { setLocale } from "#lib/i18n/index.ts";
import {
  badgeText,
  fetchMenu,
  headBadges,
  lastFetchedLabel,
  pullMenu,
  pushMenu,
  stashMenu,
} from "./toolbar";

const refs = (overrides: Partial<RefsInfo> = {}): RefsInfo => ({
  local: [
    { name: "main", sha: "a", isHead: true, upstream: "origin/main", ahead: 2, behind: 5 },
    { name: "dev", sha: "b", isHead: false, upstream: null, ahead: 9, behind: 9 },
  ],
  remotes: [],
  tags: [],
  stashes: [{ index: 0, message: "wip", sha: "c" }],
  ...overrides,
});

beforeEach(() => setLocale("en"));

describe("headBadges", () => {
  it("reads ahead / behind of the checked-out branch only", () => {
    expect(headBadges(refs())).toEqual({
      ahead: 2,
      behind: 5,
      hasUpstream: true,
      stashCount: 1,
    });
  });

  it("is empty without refs, a head branch or an upstream", () => {
    expect(headBadges(null)).toEqual({ ahead: 0, behind: 0, hasUpstream: false, stashCount: 0 });
    const detached = refs({ local: [], stashes: [] });
    expect(headBadges(detached).hasUpstream).toBe(false);
    const local = refs({
      local: [{ name: "x", sha: "a", isHead: true, upstream: null, ahead: 0, behind: 0 }],
    });
    expect(headBadges(local).hasUpstream).toBe(false);
  });
});

describe("badgeText", () => {
  it("hides zero and caps big numbers", () => {
    expect(badgeText(0, "↑")).toBe("");
    expect(badgeText(3, "↓")).toBe("↓3");
    expect(badgeText(250, "↑")).toBe("↑99+");
  });
});

describe("lastFetchedLabel", () => {
  const now = 10_000_000;
  it("describes how long ago the fetch happened", () => {
    expect(lastFetchedLabel(undefined, now)).toBe("Not fetched yet in this session");
    expect(lastFetchedLabel(now - 20_000, now)).toBe("Last fetched just now");
    expect(lastFetchedLabel(now - 5 * 60_000, now)).toBe("Last fetched 5 min ago");
    expect(lastFetchedLabel(now - 3 * 3_600_000, now)).toBe("Last fetched 3 h ago");
  });
});

describe("toolbar menus", () => {
  it("lists fetch variants and a submenu with every remote", () => {
    const items = fetchMenu(["origin", "up"], false);
    expect(items.map((i) => i.id)).toEqual(["fetch-all", "fetch-prune", "fetch-choose"]);
    expect(items[2].children?.map((c) => c.id)).toEqual(["fetch-remote:origin", "fetch-remote:up"]);
    expect(fetchMenu([], false).some((i) => i.children)).toBe(false);
  });

  it("marks the configured pull mode", () => {
    const items = pullMenu("merge", false);
    expect(items.find((i) => i.id === "pull-merge")?.label).toContain("✓");
    expect(items.find((i) => i.id === "pull-rebase")?.label).not.toContain("✓");
    expect(pullMenu("config", false).some((i) => i.label.includes("✓"))).toBe(false);
  });

  it("only offers set-upstream without one and force with one", () => {
    const without = pushMenu(false, false);
    expect(without.find((i) => i.id === "push-upstream")?.disabled).toBe(false);
    expect(without.find((i) => i.id === "push-force")?.disabled).toBe(true);
    const withUp = pushMenu(true, false);
    expect(withUp.find((i) => i.id === "push-upstream")?.disabled).toBe(true);
    expect(withUp.find((i) => i.id === "push-force")?.danger).toBe(true);
    expect(pushMenu(true, true).every((i) => i.disabled)).toBe(true);
  });

  it("offers the stash variants", () => {
    expect(stashMenu(false).map((i) => i.id)).toEqual([
      "stash",
      "stash-untracked",
      "stash-keep-index",
      "stash-staged",
    ]);
  });
});
