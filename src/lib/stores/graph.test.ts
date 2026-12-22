import { beforeEach, describe, expect, it, vi } from "vitest";
import type { CommitRow, GraphMeta } from "#lib/api/graph.ts";

vi.mock("#lib/api/graph.ts", () => ({
  loadGraph: vi.fn(),
  loadGraphPreview: vi.fn(),
  getGraphRows: vi.fn(),
  findCommitRow: vi.fn(),
  unloadGraph: vi.fn(),
}));
vi.mock("#lib/api/repo.ts", () => ({
  errorMessage: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));
vi.mock("#lib/stores/repos.svelte.ts", () => ({ refreshRefs: vi.fn(async () => {}) }));

import * as api from "#lib/api/graph.ts";
import { refreshRefs } from "#lib/stores/repos.svelte.ts";
import {
  MAX_PAGES,
  PAGE_SIZE,
  ensureGraph,
  getGraph,
  graphReloadsHeld,
  holdGraphReloads,
  loadGraphFor,
  pruneGraphs,
  releaseGraphReloads,
  resetGraphs,
} from "./graph.svelte";

const row = (i: number): CommitRow => ({
  sha: `sha${i}`,
  shortSha: `s${i}`,
  summary: `commit ${i}`,
  authorName: "A",
  authorEmail: "a@x",
  authorTime: 0,
  committerTime: 0,
  parents: [],
  isMerge: false,
  isStash: false,
  refs: [],
  graph: { column: 0, color: 0, lines: [] },
});

const TOTAL = PAGE_SIZE * 30;
const meta: GraphMeta = { total: TOTAL, maxColumns: 2, headSha: "sha0" };

beforeEach(() => {
  resetGraphs();
  vi.mocked(api.loadGraph).mockReset().mockResolvedValue(meta);
  vi.mocked(api.loadGraphPreview).mockReset().mockResolvedValue(null);
  vi.mocked(api.findCommitRow).mockReset();
  vi.mocked(refreshRefs).mockClear();
  vi.mocked(api.getGraphRows)
    .mockReset()
    .mockImplementation(async (_p, offset, limit) =>
      Array.from({ length: Math.min(limit, TOTAL - offset) }, (_, i) => row(offset + i)),
    );
});

describe("graph store", () => {
  it("shows the preview rows before the full graph is ready", async () => {
    let finish: (m: GraphMeta) => void = () => {};
    vi.mocked(api.loadGraph).mockReturnValue(new Promise((resolve) => (finish = resolve)));
    vi.mocked(api.loadGraphPreview).mockResolvedValue({
      rows: Array.from({ length: PAGE_SIZE }, (_, i) => row(i)),
      maxColumns: 1,
      headSha: "sha0",
    });
    const g = getGraph("/r");
    const loading = g.load();
    await vi.waitFor(() => expect(g.meta?.total).toBe(PAGE_SIZE));
    expect(g.rowAt(3)?.sha).toBe("sha3");
    expect(g.loading).toBe(true);
    finish(meta);
    await loading;
    expect(g.meta).toEqual(meta);
    expect(g.rowAt(3)?.sha).toBe("sha3");
    expect(g.loading).toBe(false);
  });

  it("ignores a preview that arrives after the full graph", async () => {
    let finish: (v: null) => void = () => {};
    vi.mocked(api.loadGraphPreview).mockReturnValue(new Promise((resolve) => (finish = resolve)));
    const g = getGraph("/r");
    await g.load();
    finish(null);
    await Promise.resolve();
    expect(g.meta).toEqual(meta);
  });

  it("loads meta and the first page", async () => {
    const g = getGraph("/r");
    await g.load();
    expect(g.meta).toEqual(meta);
    expect(g.loading).toBe(false);
    expect(g.rowAt(5)?.sha).toBe("sha5");
    expect(api.getGraphRows).toHaveBeenCalledWith("/r", 0, PAGE_SIZE);
  });

  it("returns undefined and fetches missing pages once", async () => {
    const g = getGraph("/r");
    await g.load();
    expect(g.rowAt(PAGE_SIZE + 1)).toBeUndefined();
    expect(g.rowAt(PAGE_SIZE + 2)).toBeUndefined();
    await g.fetchPage(1);
    expect(api.getGraphRows).toHaveBeenCalledTimes(2);
    expect(g.rowAt(PAGE_SIZE + 1)?.sha).toBe(`sha${PAGE_SIZE + 1}`);
  });

  it("bumps version when a page arrives", async () => {
    const g = getGraph("/r");
    await g.load();
    const before = g.version;
    await g.fetchPage(3);
    expect(g.version).toBe(before + 1);
  });

  it("evicts the least recently used page", async () => {
    const g = getGraph("/r");
    await g.load();
    for (let p = 1; p < MAX_PAGES; p++) await g.fetchPage(p);
    expect(g.cachedPages).toHaveLength(MAX_PAGES);
    g.rowAt(0); // page 0 becomes most recently used
    await g.fetchPage(MAX_PAGES);
    expect(g.cachedPages).toHaveLength(MAX_PAGES);
    expect(g.cachedPages).toContain(0);
    expect(g.cachedPages).not.toContain(1);
  });

  it("keeps recency right when pages are read in alternation", async () => {
    const g = getGraph("/r");
    await g.load();
    await g.fetchPage(1);
    await g.fetchPage(2);
    // Many reads of the same page (one render) must not disturb the order.
    for (let i = 0; i < 50; i++) g.rowAt(PAGE_SIZE + i);
    g.rowAt(0);
    g.rowAt(PAGE_SIZE);
    expect(g.cachedPages.slice(-2)).toEqual([0, 1]);
    for (let p = 3; p < MAX_PAGES + 1; p++) await g.fetchPage(p);
    // Page 2 was the least recently used of the early ones.
    expect(g.cachedPages).not.toContain(2);
    expect(g.cachedPages).toContain(0);
    expect(g.cachedPages).toContain(1);
  });

  it("ignores out of range rows", async () => {
    const g = getGraph("/r");
    await g.load();
    expect(g.rowAt(-1)).toBeUndefined();
    expect(g.rowAt(TOTAL)).toBeUndefined();
  });

  it("selects by index, clamping and fetching pages", async () => {
    const g = getGraph("/r");
    await g.load();
    await g.selectIndex(PAGE_SIZE * 2 + 3, "nearest");
    expect(g.selectedSha).toBe(`sha${PAGE_SIZE * 2 + 3}`);
    expect(g.selectedCommit?.summary).toBe(`commit ${PAGE_SIZE * 2 + 3}`);
    expect(g.reveal).toMatchObject({ index: PAGE_SIZE * 2 + 3, center: false });
    await g.selectIndex(-10);
    expect(g.selectedIndex).toBe(0);
    await g.selectIndex(TOTAL + 10);
    expect(g.selectedIndex).toBe(TOTAL - 1);
  });

  it("selects by sha using findCommitRow", async () => {
    const g = getGraph("/r");
    await g.load();
    vi.mocked(api.findCommitRow).mockResolvedValueOnce(42);
    expect(await g.selectSha("sha42")).toBe(true);
    expect(g.selectedIndex).toBe(42);
    expect(g.reveal?.center).toBe(true);
    vi.mocked(api.findCommitRow).mockResolvedValueOnce(null);
    expect(await g.selectSha("nope")).toBe(false);
    expect(g.selectedSha).toBe("sha42");
  });

  it("keeps the selection across a reload and drops it when the commit vanished", async () => {
    const g = getGraph("/r");
    await g.load();
    await g.selectIndex(7);
    vi.mocked(api.findCommitRow).mockResolvedValueOnce(9);
    await g.load();
    expect(g.selectedIndex).toBe(9);
    vi.mocked(api.findCommitRow).mockResolvedValueOnce(null);
    await g.load();
    expect(g.selectedSha).toBeNull();
    expect(g.selectedCommit).toBeNull();
  });

  it("reports load errors", async () => {
    vi.mocked(api.loadGraph).mockRejectedValueOnce(new Error("boom"));
    const g = getGraph("/r");
    await g.load();
    expect(g.error).toBe("boom");
    expect(g.loading).toBe(false);
  });

  it("ensureGraph loads only once; loadGraphFor also refreshes refs", async () => {
    ensureGraph("/r");
    ensureGraph("/r");
    expect(api.loadGraph).toHaveBeenCalledTimes(1);
    await loadGraphFor("/r");
    expect(refreshRefs).toHaveBeenCalledWith("/r");
  });

  it("is single-flight: overlapping loads collapse into one trailing run", async () => {
    let finish: (m: GraphMeta) => void = () => {};
    vi.mocked(api.loadGraph).mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
    const g = getGraph("/r");
    const first = g.load();
    const second = g.load();
    const third = g.load();
    expect(api.loadGraph).toHaveBeenCalledTimes(1);
    finish(meta);
    await Promise.all([first, second, third]);
    expect(api.loadGraph).toHaveBeenCalledTimes(2);
    expect(g.loading).toBe(false);
  });

  it("holds watcher reloads while an operation runs", () => {
    holdGraphReloads("/r");
    holdGraphReloads("/r");
    releaseGraphReloads("/r");
    expect(graphReloadsHeld("/r")).toBe(true);
    releaseGraphReloads("/r");
    expect(graphReloadsHeld("/r")).toBe(false);
  });

  it("limits concurrent page requests and drops pages scrolled past", async () => {
    const g = getGraph("/r");
    await g.load();
    vi.mocked(api.getGraphRows).mockClear();
    // Simulate dragging the scrollbar: one frame per page.
    for (let p = 1; p <= 10; p++) {
      g.setVisible(p * PAGE_SIZE, p * PAGE_SIZE + 50);
      g.rowAt(p * PAGE_SIZE);
    }
    expect(api.getGraphRows).toHaveBeenCalledTimes(3);
    expect(g.queuedPages).toEqual([10]); // only the page on screen waits
    await vi.waitFor(() => expect(g.cachedPages).toContain(10));
  });

  it("requests the page of the last visible row after a jump to the bottom", async () => {
    const g = getGraph("/r");
    await g.load();
    const last = TOTAL - 1;
    g.setVisible(last - 50, last);
    expect(g.rowAt(last)).toBeUndefined();
    await vi.waitFor(() => expect(g.rowAt(last)?.sha).toBe(`sha${last}`));
  });

  it("keeps memory bounded when scrolling through the whole list", async () => {
    const g = getGraph("/r");
    await g.load();
    for (let p = 0; p < 30; p++) {
      g.setVisible(p * PAGE_SIZE, p * PAGE_SIZE + 50);
      await g.fetchPage(p);
    }
    expect(g.cachedPages.length).toBeLessThanOrEqual(MAX_PAGES);
  });

  it("prunes closed repositories", () => {
    const a = getGraph("/a");
    getGraph("/b");
    pruneGraphs(["/a"]);
    expect(getGraph("/a")).toBe(a);
    expect(getGraph("/b")).not.toBeUndefined();
  });
});
