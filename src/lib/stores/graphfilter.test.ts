import { describe, expect, it } from "vitest";
import type { GraphFilter } from "#lib/api/graph.ts";
import {
  DEFAULT_FILTER,
  activeParts,
  isFilterActive,
  isRefVisible,
  isSolo,
  localKey,
  parseFilter,
  parseFilters,
  remoteKey,
  setScope,
  soloRef,
  toBackend,
  toggleRef,
} from "./graphfilter";

const main = localKey("main");
const dev = localKey("dev");
const origin = remoteKey("origin/main");
const all = [main, dev, origin];
const base = (over: Partial<GraphFilter> = {}): GraphFilter => ({
  ...DEFAULT_FILTER,
  hidden: [],
  ...over,
});

describe("graph filter model", () => {
  it("is inactive by default and active when anything narrows the graph", () => {
    expect(isFilterActive(DEFAULT_FILTER)).toBe(false);
    expect(isFilterActive(base({ scope: "current" }))).toBe(true);
    expect(isFilterActive(base({ hideRemotes: true }))).toBe(true);
    expect(isFilterActive(base({ author: "ann" }))).toBe(true);
    expect(isFilterActive(base({ author: "  " }))).toBe(false);
    expect(isFilterActive(base({ path: "src" }))).toBe(true);
  });

  it("lists the active parts", () => {
    expect(activeParts(DEFAULT_FILTER)).toEqual([]);
    expect(
      activeParts(base({ scope: "selected", hidden: [dev], hideRemotes: true, author: "a" })),
    ).toEqual(["scope", "remotes", "author"]);
  });

  it("computes branch visibility per scope", () => {
    expect(isRefVisible(base(), dev, main)).toBe(true);
    expect(isRefVisible(base({ scope: "current" }), dev, main)).toBe(false);
    expect(isRefVisible(base({ scope: "current" }), main, main)).toBe(true);
    expect(isRefVisible(base({ scope: "selected", hidden: [dev] }), dev, main)).toBe(false);
    expect(isRefVisible(base({ hideRemotes: true }), origin, main)).toBe(false);
    expect(isRefVisible(base({ hideRemotes: true }), dev, main)).toBe(true);
  });
});

describe("eye toggle and solo", () => {
  it("hides one branch and goes back to all when none is hidden", () => {
    const hidden = toggleRef(base(), dev, all, main);
    expect(hidden).toMatchObject({ scope: "selected", hidden: [dev] });
    const shown = toggleRef(hidden, dev, all, main);
    expect(shown).toMatchObject({ scope: "all", hidden: [] });
    expect(isFilterActive(shown)).toBe(false);
  });

  it("showing a branch from current-only mode keeps the others hidden", () => {
    const f = toggleRef(base({ scope: "current" }), dev, all, main);
    expect(f.scope).toBe("selected");
    expect(f.hidden).toEqual([origin]);
  });

  it("does not toggle single remotes while remotes are hidden", () => {
    const f = base({ hideRemotes: true });
    expect(toggleRef(f, origin, all, main)).toBe(f);
  });

  it("solo shows only one branch and toggles detection", () => {
    const f = soloRef(base({ hideRemotes: true }), dev, all);
    expect(f).toMatchObject({ scope: "selected", hidden: [main, origin], hideRemotes: false });
    expect(isSolo(f, dev, all)).toBe(true);
    expect(isSolo(f, main, all)).toBe(false);
    expect(isSolo(base(), dev, all)).toBe(false);
    expect(soloRef(base(), main, [main]).scope).toBe("all");
  });

  it("changing the scope clears stale hidden refs", () => {
    expect(setScope(base({ scope: "selected", hidden: [dev] }), "all").hidden).toEqual([]);
    expect(setScope(base({ scope: "selected", hidden: [dev] }), "selected").hidden).toEqual([dev]);
  });
});

describe("persistence", () => {
  it("sanitises stored filters", () => {
    expect(parseFilter(null)).toEqual(DEFAULT_FILTER);
    expect(
      parseFilter({ scope: "bogus", hidden: ["a", 1], hideRemotes: "x", author: 3, path: "p" }),
    ).toEqual({ ...DEFAULT_FILTER, hidden: ["a"], path: "p" });
  });

  it("drops inactive and corrupt entries", () => {
    const raw = JSON.stringify({
      "/repo/a": { scope: "current" },
      "/repo/b": { scope: "all" },
    });
    expect(Object.keys(parseFilters(raw))).toEqual(["/repo/a"]);
    expect(parseFilters("{not json")).toEqual({});
    expect(parseFilters(null)).toEqual({});
  });

  it("trims text for the backend without mutating the stored filter", () => {
    const f = base({ author: " ann ", path: " src " });
    const sent = toBackend(f);
    expect(sent).toMatchObject({ author: "ann", path: "src" });
    expect(f.author).toBe(" ann ");
  });
});
