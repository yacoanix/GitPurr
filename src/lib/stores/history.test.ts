import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileDiff } from "$lib/api/diff";
import type { BlameResult, HistoryEntry, HistoryPage } from "$lib/api/history";

vi.mock("$lib/api/diff", () => ({ getFileDiff: vi.fn() }));
vi.mock("$lib/api/history", () => ({ getFileHistory: vi.fn(), getBlame: vi.fn() }));
vi.mock("$lib/api/repo", () => ({
  errorMessage: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

import * as diffApi from "$lib/api/diff";
import * as api from "$lib/api/history";
import {
  diffCounts,
  getHistory,
  pruneHistories,
  RepoHistory,
  resetHistories,
} from "./history.svelte";
import { prefs } from "./prefs.svelte";

const entry = (sha: string, path = "a.ts"): HistoryEntry => ({
  sha,
  shortSha: sha.slice(0, 7),
  summary: sha,
  authorName: "A",
  authorTime: 0,
  path,
  oldPath: null,
  status: "modified",
});

const page = (shas: string[], hasMore: boolean, scanned: number): HistoryPage => ({
  entries: shas.map((s) => entry(s)),
  hasMore,
  scanned,
  nextPath: "a.ts",
});

const fileDiff = (path: string): FileDiff => ({
  path,
  oldPath: null,
  status: "modified",
  isBinary: false,
  hunks: [
    {
      header: "@@",
      oldStart: 1,
      oldLines: 1,
      newStart: 1,
      newLines: 2,
      lines: [
        { kind: "del", oldNo: 1, newNo: null, content: "x" },
        { kind: "add", oldNo: null, newNo: 1, content: "y" },
        { kind: "add", oldNo: null, newNo: 2, content: "z" },
        { kind: "context", oldNo: 2, newNo: 3, content: "w" },
      ],
    },
  ],
  truncated: false,
});

beforeEach(() => {
  vi.mocked(api.getFileHistory)
    .mockReset()
    .mockResolvedValue(page(["c3", "c2"], false, 5));
  vi.mocked(api.getBlame).mockReset();
  vi.mocked(diffApi.getFileDiff)
    .mockReset()
    .mockImplementation(async (_p, _s, file) => fileDiff(file));
  prefs.diffIgnoreWhitespace = false;
  resetHistories();
});

describe("RepoHistory", () => {
  it("loads the first page and shows the diff of the newest entry", async () => {
    const h = new RepoHistory("/r");
    await h.openHistory("a.ts", "c3");
    expect(h.mode).toBe("history");
    expect(api.getFileHistory).toHaveBeenCalledWith("/r", "a.ts", "c3", null, 50);
    expect(h.entries.map((e) => e.sha)).toEqual(["c3", "c2"]);
    expect(h.selectedSha).toBe("c3");
    expect(diffApi.getFileDiff).toHaveBeenCalledWith("/r", "c3", "a.ts", false);
    expect(h.diff?.path).toBe("a.ts");
    expect(h.change).toMatchObject({ status: "modified", additions: 2, deletions: 1 });
    expect(h.listLoading).toBe(false);
  });

  it("uses the entry path (rename) and caches diffs per whitespace option", async () => {
    vi.mocked(api.getFileHistory).mockResolvedValue({
      entries: [entry("c2", "new.ts"), entry("c1", "old.ts")],
      hasMore: false,
      scanned: 2,
      nextPath: "old.ts",
    });
    const h = new RepoHistory("/r");
    await h.openHistory("new.ts", null);
    await h.selectEntry("c1");
    expect(diffApi.getFileDiff).toHaveBeenLastCalledWith("/r", "c1", "old.ts", false);
    await h.selectEntry("c2");
    expect(diffApi.getFileDiff).toHaveBeenCalledTimes(2);
    prefs.diffIgnoreWhitespace = true;
    h.reload();
    await vi.waitFor(() => expect(diffApi.getFileDiff).toHaveBeenCalledTimes(3));
    expect(diffApi.getFileDiff).toHaveBeenLastCalledWith("/r", "c2", "new.ts", true);
  });

  it("paginates with the cursor of the previous page", async () => {
    vi.mocked(api.getFileHistory)
      .mockResolvedValueOnce(page(["c3"], true, 4))
      .mockResolvedValueOnce(page(["c2"], false, 9));
    const h = new RepoHistory("/r");
    await h.openHistory("a.ts", null);
    expect(h.hasMore).toBe(true);
    await h.loadMore();
    expect(api.getFileHistory).toHaveBeenLastCalledWith(
      "/r",
      "a.ts",
      null,
      { scanned: 4, trackedPath: "a.ts" },
      50,
    );
    expect(h.entries.map((e) => e.sha)).toEqual(["c3", "c2"]);
    expect(h.hasMore).toBe(false);
    await h.loadMore();
    expect(api.getFileHistory).toHaveBeenCalledTimes(2);
  });

  it("reports list and diff errors", async () => {
    vi.mocked(api.getFileHistory).mockRejectedValueOnce(new Error("no head"));
    const h = new RepoHistory("/r");
    await h.openHistory("a.ts", null);
    expect(h.listError).toBe("no head");
    expect(h.listLoading).toBe(false);

    vi.mocked(diffApi.getFileDiff).mockRejectedValueOnce(new Error("merge"));
    await h.openHistory("a.ts", null);
    expect(h.error).toBe("merge");
    expect(h.loading).toBe(false);
  });

  it("ignores a stale history response", async () => {
    let resolveFirst: (p: HistoryPage) => void = () => {};
    vi.mocked(api.getFileHistory).mockImplementationOnce(
      () => new Promise<HistoryPage>((r) => (resolveFirst = r)),
    );
    const h = new RepoHistory("/r");
    const first = h.openHistory("old.ts", null);
    await h.openHistory("a.ts", null);
    resolveFirst(page(["stale"], false, 1));
    await first;
    expect(h.filePath).toBe("a.ts");
    expect(h.entries.map((e) => e.sha)).toEqual(["c3", "c2"]);
  });

  it("loads a blame and closes", async () => {
    const result: BlameResult = {
      sha: "h",
      path: "a.ts",
      lines: ["x"],
      hunks: [],
      isBinary: false,
      tooLarge: false,
    };
    vi.mocked(api.getBlame).mockResolvedValueOnce(result);
    const h = new RepoHistory("/r");
    await h.openBlame("a.ts", null);
    expect(api.getBlame).toHaveBeenCalledWith("/r", "a.ts", null);
    expect(h.mode).toBe("blame");
    expect(h.blame).toBe(result);

    vi.mocked(api.getBlame).mockRejectedValueOnce(new Error("missing"));
    await h.openBlame("b.ts", "c1");
    expect(h.blame).toBeNull();
    expect(h.blameError).toBe("missing");
    h.close();
    expect(h.mode).toBeNull();
  });

  it("keeps one store per repository and prunes closed ones", () => {
    const a = getHistory("/a");
    expect(getHistory("/a")).toBe(a);
    pruneHistories(["/b"]);
    expect(getHistory("/a")).not.toBe(a);
  });

  it("counts diff lines", () => {
    expect(diffCounts(fileDiff("a"))).toEqual({ additions: 2, deletions: 1 });
  });
});
