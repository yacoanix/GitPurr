import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("#lib/api/graph.ts", () => ({
  resolveCommit: vi.fn(),
  loadGraph: vi.fn(),
  loadGraphPreview: vi.fn(async () => null),
  getGraphRows: vi.fn(),
  findCommitRow: vi.fn(),
  unloadGraph: vi.fn(),
}));
vi.mock("#lib/api/repo.ts", () => ({
  errorMessage: (e: unknown) => String(e),
}));
vi.mock("#lib/stores/repos.svelte.ts", () => ({ refreshRefs: vi.fn(async () => {}) }));
vi.mock("#lib/stores/ops.svelte.ts", () => ({ warn: vi.fn() }));

import * as api from "#lib/api/graph.ts";
import { getGraph, resetGraphs } from "./graph.svelte";
import { goToCommit, goToHead } from "./goto";

const SHA = "a".repeat(40);

beforeEach(() => {
  vi.resetAllMocks();
  resetGraphs();
});

describe("go to commit", () => {
  it("reports unknown names", async () => {
    vi.mocked(api.resolveCommit).mockResolvedValue(null);
    expect(await goToCommit("/r", "nope")).toBe("not-found");
  });

  it("selects the commit and loads its page", async () => {
    vi.mocked(api.resolveCommit).mockResolvedValue(SHA);
    vi.mocked(api.findCommitRow).mockResolvedValue(450);
    const row = { sha: SHA, graph: { column: 0, color: 0, lines: [] } };
    const filler = { sha: "b".repeat(40), graph: { column: 0, color: 0, lines: [] } };
    const page = Array.from({ length: 200 }, (_, i) => (i === 50 ? row : filler)) as never;
    vi.mocked(api.getGraphRows).mockResolvedValue(page);
    const graph = getGraph("/r");
    graph.meta = { total: 1000, maxColumns: 1, headSha: SHA };
    expect(await goToCommit("/r", "main")).toBe("found");
    expect(api.getGraphRows).toHaveBeenCalledWith("/r", 400, 200);
    expect(graph.selectedIndex).toBe(450);
    expect(graph.reveal?.center).toBe(true);
  });

  it("tells a filtered-out commit apart from an unknown one", async () => {
    vi.mocked(api.resolveCommit).mockResolvedValue(SHA);
    vi.mocked(api.findCommitRow).mockResolvedValue(null);
    expect(await goToCommit("/r", "main")).toBe("hidden");
  });
});

describe("go to HEAD", () => {
  it("needs a known HEAD", async () => {
    getGraph("/r").meta = { total: 0, maxColumns: 1, headSha: null };
    expect(await goToHead("/r")).toBe("not-found");
  });

  it("jumps to the HEAD row", async () => {
    vi.mocked(api.findCommitRow).mockResolvedValue(0);
    const row = { sha: SHA, graph: { column: 0, color: 0, lines: [] } } as never;
    vi.mocked(api.getGraphRows).mockResolvedValue([row]);
    const graph = getGraph("/r");
    graph.meta = { total: 5, maxColumns: 1, headSha: SHA };
    expect(await goToHead("/r")).toBe("found");
    expect(graph.selectedSha).toBe(SHA);
  });

  it("reports a HEAD hidden by the filters", async () => {
    vi.mocked(api.findCommitRow).mockResolvedValue(null);
    getGraph("/r").meta = { total: 5, maxColumns: 1, headSha: SHA };
    expect(await goToHead("/r")).toBe("hidden");
  });
});
