import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CommitDetail, FileDiff } from "$lib/api/diff";

vi.mock("$lib/api/diff", () => ({
  getCommitDetail: vi.fn(),
  getFileDiff: vi.fn(),
  getCompareDetail: vi.fn(),
  getCompareFileDiff: vi.fn(),
  searchCommits: vi.fn(),
}));
vi.mock("$lib/api/repo", () => ({
  errorMessage: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

import * as api from "$lib/api/diff";
import { DEBOUNCE_MS, DETAIL_CACHE_SIZE, RepoDetail } from "./detail.svelte";
import { prefs } from "./prefs.svelte";

const detail = (sha: string, files = ["a.ts", "b.ts"]): CommitDetail => ({
  sha,
  summary: sha,
  body: "",
  authorName: "A",
  authorEmail: "a@x",
  authorTime: 0,
  committerName: "A",
  committerEmail: "a@x",
  committerTime: 0,
  parents: [],
  files: files.map((path) => ({
    path,
    oldPath: null,
    status: "modified",
    additions: 1,
    deletions: 0,
    isBinary: false,
  })),
  stats: { filesChanged: files.length, additions: files.length, deletions: 0 },
});

const brief = (sha: string) => ({
  sha,
  shortSha: sha.slice(0, 7),
  summary: sha,
  authorName: "A",
  authorTime: 0,
});

const diff = (path: string): FileDiff => ({
  path,
  oldPath: null,
  status: "modified",
  isBinary: false,
  hunks: [],
  truncated: false,
});

beforeEach(() => {
  vi.useFakeTimers();
  vi.mocked(api.getCommitDetail)
    .mockReset()
    .mockImplementation(async (_p, sha) => detail(sha));
  vi.mocked(api.getFileDiff)
    .mockReset()
    .mockImplementation(async (_p, _s, file) => diff(file));
  vi.mocked(api.getCompareDetail)
    .mockReset()
    .mockImplementation(async (_p, from, to) => ({
      from: brief(from),
      to: brief(to),
      files: detail(to, ["c.ts"]).files,
      stats: { filesChanged: 1, additions: 1, deletions: 0 },
    }));
  vi.mocked(api.getCompareFileDiff)
    .mockReset()
    .mockImplementation(async (_p, _f, _t, file) => diff(file));
  prefs.diffIgnoreWhitespace = false;
});
afterEach(() => vi.useRealTimers());

describe("RepoDetail", () => {
  it("debounces rapid requests and only loads the last one", async () => {
    const d = new RepoDetail("/r");
    d.request("a");
    d.request("b");
    d.request("c");
    expect(d.loading).toBe(true);
    expect(api.getCommitDetail).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
    expect(api.getCommitDetail).toHaveBeenCalledTimes(1);
    expect(api.getCommitDetail).toHaveBeenCalledWith("/r", "c");
    expect(d.detail?.sha).toBe("c");
    expect(d.loading).toBe(false);
  });

  it("ignores a stale response that resolves after a newer request", async () => {
    let resolveA: (v: CommitDetail) => void = () => {};
    vi.mocked(api.getCommitDetail).mockImplementation((_p, sha) =>
      sha === "a" ? new Promise<CommitDetail>((r) => (resolveA = r)) : Promise.resolve(detail(sha)),
    );
    const d = new RepoDetail("/r");
    d.request("a");
    await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
    d.request("b");
    await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
    expect(d.detail?.sha).toBe("b");
    resolveA(detail("a"));
    await vi.advanceTimersByTimeAsync(0);
    expect(d.detail?.sha).toBe("b");
  });

  it("serves cached details without calling the backend", async () => {
    const d = new RepoDetail("/r");
    d.request("a");
    await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
    d.request("b");
    await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
    d.request("a");
    expect(d.detail?.sha).toBe("a");
    expect(d.loading).toBe(false);
    expect(api.getCommitDetail).toHaveBeenCalledTimes(2);
  });

  it("evicts the oldest details beyond the cache size", async () => {
    const d = new RepoDetail("/r");
    for (let i = 0; i < DETAIL_CACHE_SIZE + 5; i++) {
      d.request(`s${i}`);
      await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
    }
    expect(d.cachedDetails).toBe(DETAIL_CACHE_SIZE);
    d.request("s0");
    expect(d.loading).toBe(true);
  });

  it("reports errors and clears everything for a null selection", async () => {
    vi.mocked(api.getCommitDetail).mockRejectedValue(new Error("boom"));
    const d = new RepoDetail("/r");
    d.request("a");
    await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
    expect(d.error).toBe("boom");
    d.request(null);
    expect(d.error).toBeNull();
    expect(d.detail).toBeNull();
  });

  it("loads and caches file diffs, and steps between files", async () => {
    const d = new RepoDetail("/r");
    d.request("a");
    await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
    await d.selectFile("a.ts");
    expect(d.diffOpen).toBe(true);
    expect(d.diff?.path).toBe("a.ts");
    await d.stepFile(1);
    expect(d.selectedFile).toBe("b.ts");
    await d.stepFile(1);
    expect(d.selectedFile).toBe("b.ts");
    await d.stepFile(-1);
    expect(d.diff?.path).toBe("a.ts");
    expect(api.getFileDiff).toHaveBeenCalledTimes(2);
  });

  it("closes the diff and drops the file when the commit changes", async () => {
    const d = new RepoDetail("/r");
    d.request("a");
    await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
    await d.selectFile("a.ts");
    d.request("b");
    expect(d.diffOpen).toBe(false);
    expect(d.selectedFile).toBeNull();
    expect(d.diff).toBeNull();
  });

  it("requests whitespace-insensitive diffs and caches both variants apart", async () => {
    const d = new RepoDetail("/r");
    d.request("a");
    await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
    await d.selectFile("a.ts");
    expect(api.getFileDiff).toHaveBeenLastCalledWith("/r", "a", "a.ts", false);
    prefs.diffIgnoreWhitespace = true;
    await d.reloadDiff();
    expect(api.getFileDiff).toHaveBeenLastCalledWith("/r", "a", "a.ts", true);
    prefs.diffIgnoreWhitespace = false;
    await d.reloadDiff();
    expect(api.getFileDiff).toHaveBeenCalledTimes(2);
    expect(d.diffOpen).toBe(true);
  });

  it("compares two commits and swaps the file list", async () => {
    const d = new RepoDetail("/r");
    d.request("a");
    await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
    await d.startCompare("a", "z");
    expect(d.comparing).toBe(true);
    expect(d.compare?.from.sha).toBe("a");
    expect(d.compare?.to.sha).toBe("z");
    expect(d.files.map((f) => f.path)).toEqual(["c.ts"]);
    await d.selectFile("c.ts");
    expect(api.getCompareFileDiff).toHaveBeenCalledWith("/r", "a", "z", "c.ts", false);
    expect(api.getFileDiff).not.toHaveBeenCalled();
    expect(d.diffOpen).toBe(true);

    d.exitCompare();
    expect(d.comparing).toBe(false);
    expect(d.compare).toBeNull();
    expect(d.diffOpen).toBe(false);
    expect(d.files.map((f) => f.path)).toEqual(["a.ts", "b.ts"]);
  });

  it("leaves compare mode when another commit is selected and ignores self-compare", async () => {
    const d = new RepoDetail("/r");
    d.request("a");
    await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
    await d.startCompare("a", "a");
    expect(d.comparing).toBe(false);
    await d.startCompare("a", "z");
    d.request("b");
    expect(d.comparing).toBe(false);
  });

  it("reports compare errors", async () => {
    vi.mocked(api.getCompareDetail).mockRejectedValue(new Error("bad"));
    const d = new RepoDetail("/r");
    d.request("a");
    await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
    await d.startCompare("a", "z");
    expect(d.compareError).toBe("bad");
    expect(d.compareLoading).toBe(false);
  });
});
