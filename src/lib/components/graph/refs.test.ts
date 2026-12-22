import { describe, expect, it } from "vitest";
import type { RefLabel } from "#lib/api/graph.ts";
import { fitPills, groupRefs, pillState, pillWidth, prBadgeWidth } from "./refs";
import { DEFAULT_WIDTHS, MAX_WIDTH, clampWidth, loadWidths } from "./columns";

const ref = (name: string, kind: RefLabel["kind"], isCurrent = false): RefLabel => ({
  name,
  kind,
  isCurrent,
});

describe("groupRefs", () => {
  it("merges a local branch with its remote", () => {
    const pills = groupRefs([ref("main", "local"), ref("origin/main", "remote")]);
    expect(pills).toHaveLength(1);
    expect(pills[0]).toMatchObject({ label: "main", local: true, remote: "origin" });
  });

  it("keeps unmatched remotes and tags separate, current first", () => {
    const pills = groupRefs([
      ref("v1", "tag"),
      ref("origin/dev", "remote"),
      ref("main", "local", true),
    ]);
    expect(pills.map((p) => p.label)).toEqual(["main", "v1", "origin/dev"]);
    expect(pills[1].tag).toBe(true);
    expect(pills[2]).toMatchObject({ local: false, remote: "origin" });
  });
});

describe("fitPills", () => {
  const pills = groupRefs(["a", "b", "c", "d"].map((n) => ref(`feature-${n}`, "local")));

  it("shows everything when it fits", () => {
    expect(fitPills(pills, 2000).hidden).toHaveLength(0);
  });

  it("hides overflow behind a chip but always shows one", () => {
    const fit = fitPills(pills, 150);
    expect(fit.shown.length).toBeGreaterThanOrEqual(1);
    expect(fit.shown.length + fit.hidden.length).toBe(4);
    expect(fit.hidden.length).toBeGreaterThan(0);
    expect(fitPills(pills, 10).shown).toHaveLength(1);
  });

  it("counts the width of extra badges", () => {
    const total = 4 * (pillWidth(pills[0]) + 4);
    expect(fitPills(pills, total).hidden).toHaveLength(0);
    const fit = fitPills(pills, total, () => prBadgeWidth(123));
    expect(fit.hidden.length).toBeGreaterThan(0);
  });
});

describe("column widths", () => {
  it("clamps widths", () => {
    expect(clampWidth("ref", 5)).toBe(80);
    expect(clampWidth("ref", 99999)).toBe(MAX_WIDTH);
  });

  it("loads saved widths with fallbacks", () => {
    const storage = { getItem: () => JSON.stringify({ ref: 300, author: "x", sha: 1 }) };
    expect(loadWidths(storage)).toEqual({ ...DEFAULT_WIDTHS, ref: 300, sha: 56 });
    expect(loadWidths({ getItem: () => "{not json" })).toEqual(DEFAULT_WIDTHS);
    expect(loadWidths(undefined)).toEqual(DEFAULT_WIDTHS);
  });
});

describe("groupRefs identifiers", () => {
  it("exposes branch, remote and tag names for menus and drag & drop", () => {
    const pills = groupRefs([
      ref("main", "local", true),
      ref("origin/main", "remote"),
      ref("origin/dev", "remote"),
      ref("v1", "tag"),
    ]);
    expect(pills[0]).toMatchObject({ localName: "main", remoteRef: "origin/main", tagName: null });
    const dev = pills.find((p) => p.label === "origin/dev");
    expect(dev).toMatchObject({ localName: null, remoteRef: "origin/dev" });
    expect(pills.find((p) => p.tag)).toMatchObject({ tagName: "v1", localName: null });
  });
});

describe("pillState", () => {
  it("tells local-only, remote-only and in-sync pills apart", () => {
    const pills = groupRefs([
      ref("main", "local"),
      ref("origin/main", "remote"),
      ref("dev", "local"),
      ref("origin/other", "remote"),
      ref("v1", "tag"),
    ]);
    const state = (label: string) => pillState(pills.find((p) => p.label === label)!);
    expect(state("main")).toBe("sync");
    expect(state("dev")).toBe("local");
    expect(state("origin/other")).toBe("remote");
    expect(state("v1")).toBeNull();
  });

  it("reserves room for two icons only on in-sync pills", () => {
    const [sync] = groupRefs([ref("main", "local"), ref("origin/main", "remote")]);
    const [local] = groupRefs([ref("main", "local")]);
    expect(pillWidth(sync)).toBe(pillWidth(local) + 18);
  });
});
