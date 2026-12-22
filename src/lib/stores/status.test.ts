import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { FileChange } from "#lib/api/diff.ts";
import type { WorkingStatus } from "#lib/api/status.ts";

vi.mock("#lib/api/status.ts", () => ({
  getStatus: vi.fn(),
  getWorkingDiff: vi.fn(),
  stageFiles: vi.fn(),
  unstageFiles: vi.fn(),
  stageAll: vi.fn(),
  unstageAll: vi.fn(),
  discardFiles: vi.fn(),
  applyPatchSelection: vi.fn(),
  removeIndexLock: vi.fn(),
}));
vi.mock("#lib/stores/dialogs.svelte.ts", () => ({ askConfirm: vi.fn() }));
vi.mock("#lib/api/repo.ts", () => ({
  errorMessage: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));
const graph = { meta: { total: 1 } as object | null };
vi.mock("#lib/stores/graph.svelte.ts", () => ({
  getGraph: vi.fn(() => graph),
  graphReloadsHeld: vi.fn(() => false),
  loadGraphFor: vi.fn(async () => {}),
}));
vi.mock("#lib/stores/repos.svelte.ts", () => ({ repos: { error: null as string | null } }));

import * as api from "#lib/api/status.ts";
import { askConfirm } from "#lib/stores/dialogs.svelte.ts";
import { loadGraphFor } from "#lib/stores/graph.svelte.ts";
import { repos } from "#lib/stores/repos.svelte.ts";
import {
  GRAPH_DEBOUNCE_MS,
  REFRESH_DEBOUNCE_MS,
  changedCount,
  ensureStatus,
  getRepoStatus,
  handleRepoChanged,
  moveFiles,
  pathsOf,
  pruneStatuses,
  resetStatuses,
} from "./status.svelte";

const file = (path: string, extra: Partial<FileChange> = {}): FileChange => ({
  path,
  oldPath: null,
  status: "modified",
  additions: 1,
  deletions: 0,
  isBinary: false,
  ...extra,
});
const status = (s: Partial<WorkingStatus> = {}): WorkingStatus => ({
  staged: [],
  unstaged: [],
  conflicted: [],
  untrackedCount: 0,
  ...s,
});

beforeEach(() => {
  resetStatuses();
  repos.error = null;
  graph.meta = { total: 1 };
  for (const fn of Object.values(api)) (fn as ReturnType<typeof vi.fn>).mockReset?.();
  vi.mocked(loadGraphFor).mockClear();
  vi.mocked(api.getStatus).mockResolvedValue(status());
  vi.mocked(api.getWorkingDiff).mockResolvedValue({
    path: "a.txt",
    oldPath: null,
    status: "modified",
    isBinary: false,
    hunks: [],
    truncated: false,
  });
});

afterEach(() => {
  vi.useRealTimers();
});

describe("helpers", () => {
  it("pathsOf includes the old path of renames once", () => {
    const files = [file("b.txt", { oldPath: "a.txt", status: "renamed" }), file("c.txt")];
    expect(pathsOf(files)).toEqual(["b.txt", "a.txt", "c.txt"]);
  });

  it("changedCount counts distinct paths", () => {
    expect(changedCount(null)).toBe(0);
    expect(
      changedCount(
        status({ staged: [file("a")], unstaged: [file("a"), file("b")], conflicted: ["c"] }),
      ),
    ).toBe(3);
  });
});

describe("RepoStatus", () => {
  it("loads the status and exposes the WIP count", async () => {
    vi.mocked(api.getStatus).mockResolvedValue(status({ unstaged: [file("a"), file("b")] }));
    const s = getRepoStatus("/r");
    expect(s.hasChanges).toBe(false);
    await s.refresh();
    expect(s.count).toBe(2);
    expect(s.hasChanges).toBe(true);
  });

  it("ensureStatus loads only once", async () => {
    ensureStatus("/r");
    ensureStatus("/r");
    await vi.waitFor(() => expect(getRepoStatus("/r").status).not.toBeNull());
    expect(api.getStatus).toHaveBeenCalledTimes(1);
  });

  it("debounces scheduled refreshes", () => {
    vi.useFakeTimers();
    const s = getRepoStatus("/r");
    s.scheduleRefresh();
    s.scheduleRefresh();
    s.scheduleRefresh();
    expect(api.getStatus).not.toHaveBeenCalled();
    vi.advanceTimersByTime(REFRESH_DEBOUNCE_MS + 1);
    expect(api.getStatus).toHaveBeenCalledTimes(1);
  });

  it("coalesces overlapping refreshes into one trailing read and drops the stale answer", async () => {
    let resolveFirst: (s: WorkingStatus) => void = () => {};
    vi.mocked(api.getStatus)
      .mockImplementationOnce(() => new Promise((r) => (resolveFirst = r)))
      .mockResolvedValueOnce(status({ unstaged: [file("new")] }));
    const s = getRepoStatus("/r");
    const first = s.refresh();
    const others = [s.refresh(), s.refresh(), s.refresh()];
    resolveFirst(status({ unstaged: [file("stale")] }));
    await Promise.all([first, ...others]);
    expect(api.getStatus).toHaveBeenCalledTimes(2);
    expect(s.unstaged.map((f) => f.path)).toEqual(["new"]);
    expect(s.loading).toBe(false);
  });

  it("follows the selected file to the other side after staging it", async () => {
    vi.mocked(api.getStatus).mockResolvedValue(status({ unstaged: [file("a.txt")] }));
    const s = getRepoStatus("/r");
    await s.refresh();
    await s.selectFile("a.txt", false);
    expect(s.diffOpen).toBe(true);
    vi.mocked(api.getStatus).mockResolvedValue(status({ staged: [file("a.txt")] }));
    await s.stage([file("a.txt")]);
    expect(api.stageFiles).toHaveBeenCalledWith("/r", ["a.txt"]);
    expect(s.selection).toEqual({ path: "a.txt", staged: true });
    expect(api.getWorkingDiff).toHaveBeenLastCalledWith(
      "/r",
      "a.txt",
      true,
      false,
      undefined,
      undefined,
    );
  });

  it("closes the diff when the selected file disappears", async () => {
    vi.mocked(api.getStatus).mockResolvedValue(status({ unstaged: [file("a.txt")] }));
    const s = getRepoStatus("/r");
    await s.refresh();
    await s.selectFile("a.txt", false);
    vi.mocked(api.getStatus).mockResolvedValue(status());
    await s.refresh();
    expect(s.selection).toBeNull();
    expect(s.diffOpen).toBe(false);
  });

  it("drops checked paths that are no longer listed", async () => {
    vi.mocked(api.getStatus).mockResolvedValue(status({ unstaged: [file("a"), file("b")] }));
    const s = getRepoStatus("/r");
    await s.refresh();
    s.checkedUnstaged = new Set(["a", "b"]);
    vi.mocked(api.getStatus).mockResolvedValue(status({ unstaged: [file("b")] }));
    await s.refresh();
    expect([...s.checkedUnstaged]).toEqual(["b"]);
  });

  it("reports action failures and still refreshes", async () => {
    vi.mocked(api.discardFiles).mockRejectedValue(new Error("nope"));
    const s = getRepoStatus("/r");
    const ok = await s.discard([file("a")]);
    expect(ok).toBe(false);
    expect(repos.error).toBe("nope");
    expect(api.getStatus).toHaveBeenCalled();
    expect(s.busy).toBe(false);
  });

  it("offers to remove a stale index lock and retries", async () => {
    const locked = { kind: "indexLocked", message: "git error: index.lock: File exists" };
    vi.mocked(api.stageFiles).mockRejectedValueOnce(locked).mockResolvedValueOnce();
    vi.mocked(askConfirm).mockResolvedValue(true);
    const s = getRepoStatus("/r");
    expect(await s.stage([file("a")])).toBe(true);
    expect(api.removeIndexLock).toHaveBeenCalledWith("/r");
    expect(api.stageFiles).toHaveBeenCalledTimes(2);
  });

  it("keeps the lock when the user declines to remove it", async () => {
    const locked = Object.assign(new Error("locked"), { kind: "indexLocked" });
    vi.mocked(api.stageFiles).mockRejectedValue(locked);
    vi.mocked(askConfirm).mockResolvedValue(false);
    const s = getRepoStatus("/r");
    expect(await s.stage([file("a")])).toBe(false);
    expect(api.removeIndexLock).not.toHaveBeenCalled();
    expect(repos.error).toBe("locked");
  });

  it("forwards hunk and line selections", async () => {
    const s = getRepoStatus("/r");
    await s.applyPatch({
      filePath: "a.txt",
      staged: false,
      hunkIndex: 1,
      lineIndices: [2, 3],
      action: "stage",
    });
    expect(api.applyPatchSelection).toHaveBeenCalledWith("/r", {
      filePath: "a.txt",
      staged: false,
      hunkIndex: 1,
      lineIndices: [2, 3],
      action: "stage",
    });
  });
});

describe("rapid actions", () => {
  const deferred = () => {
    let resolve: () => void = () => {};
    const promise = new Promise<void>((r) => (resolve = r));
    return { promise, resolve };
  };

  it("moves files optimistically before the backend answers", async () => {
    vi.mocked(api.getStatus).mockResolvedValue(status({ unstaged: [file("a"), file("b")] }));
    const s = getRepoStatus("/r");
    await s.refresh();
    const gate = deferred();
    vi.mocked(api.stageAll).mockReturnValue(gate.promise);
    vi.mocked(api.getStatus).mockResolvedValue(status({ staged: [file("a"), file("b")] }));
    const done = s.stageAllFiles();
    expect(s.busy).toBe(true);
    expect(s.pendingKind).toBe("stageAll");
    expect(s.unstaged).toEqual([]);
    expect(s.staged.map((f) => f.path)).toEqual(["a", "b"]);
    gate.resolve();
    expect(await done).toBe(true);
    expect(s.busy).toBe(false);
    expect(s.pendingKind).toBeNull();
  });

  it("reuses a running stage all instead of queueing a copy", async () => {
    vi.mocked(api.getStatus).mockResolvedValue(status({ unstaged: [file("a")] }));
    const s = getRepoStatus("/r");
    await s.refresh();
    const gate = deferred();
    vi.mocked(api.stageAll).mockReturnValue(gate.promise);
    const first = s.stageAllFiles();
    const again = [s.stageAllFiles(), s.stageAllFiles()];
    gate.resolve();
    await Promise.all([first, ...again]);
    expect(api.stageAll).toHaveBeenCalledTimes(1);
  });

  it("keeps only the latest queued all-action and refreshes once for a burst of 30 clicks", async () => {
    vi.mocked(api.getStatus).mockResolvedValue(status({ unstaged: [file("a")] }));
    const s = getRepoStatus("/r");
    await s.refresh();
    vi.mocked(api.getStatus).mockClear();
    const gate = deferred();
    vi.mocked(api.stageAll).mockReturnValue(gate.promise);
    vi.mocked(api.unstageAll).mockResolvedValue();
    const clicks: Promise<boolean>[] = [];
    for (let i = 0; i < 30; i++) {
      clicks.push(i % 2 === 0 ? s.stageAllFiles() : s.unstageAllFiles());
    }
    // Watcher events during the burst must not read a half-done state.
    await s.refresh();
    expect(api.getStatus).not.toHaveBeenCalled();
    vi.mocked(api.getStatus).mockResolvedValue(status({ unstaged: [file("a")] }));
    gate.resolve();
    const results = await Promise.all(clicks);
    // Running stage all + the last queued unstage all; everything in between was dropped.
    expect(api.stageAll).toHaveBeenCalledTimes(1);
    expect(api.unstageAll).toHaveBeenCalledTimes(1);
    expect(results.filter(Boolean)).toHaveLength(2);
    expect(api.getStatus).toHaveBeenCalledTimes(1);
    expect(s.busy).toBe(false);
    expect(s.unstaged.map((f) => f.path)).toEqual(["a"]);
  });

  it("runs different writes in order", async () => {
    const order: string[] = [];
    vi.mocked(api.stageFiles).mockImplementation(async () => void order.push("stage"));
    vi.mocked(api.discardFiles).mockImplementation(async () => void order.push("discard"));
    const s = getRepoStatus("/r");
    await Promise.all([s.stage([file("a")]), s.discard([file("b")]), s.stage([file("c")])]);
    expect(order).toEqual(["stage", "discard", "stage"]);
  });
});

describe("moveFiles", () => {
  it("moves files to the other side, replaces duplicates and keeps the rest", () => {
    const before = status({
      staged: [file("a", { additions: 9 })],
      unstaged: [file("a"), file("b"), file("c")],
    });
    const after = moveFiles(before, [file("a"), file("c")], true);
    expect(after.unstaged.map((f) => f.path)).toEqual(["b"]);
    expect(after.staged.map((f) => f.path)).toEqual(["a", "c"]);
    expect(after.staged[0].additions).toBe(1);
    expect(moveFiles(before, [file("zzz")], true)).toBe(before);
  });

  it("unstages", () => {
    const after = moveFiles(status({ staged: [file("a")] }), [file("a")], false);
    expect(after.staged).toEqual([]);
    expect(after.unstaged.map((f) => f.path)).toEqual(["a"]);
  });
});

describe("handleRepoChanged", () => {
  it("refreshes the status on workdir and index changes only", () => {
    vi.useFakeTimers();
    getRepoStatus("/r");
    handleRepoChanged({ path: "/r", kind: "workdir" });
    handleRepoChanged({ path: "/r", kind: "index" });
    vi.advanceTimersByTime(GRAPH_DEBOUNCE_MS + REFRESH_DEBOUNCE_MS);
    expect(api.getStatus).toHaveBeenCalledTimes(1);
    expect(loadGraphFor).not.toHaveBeenCalled();
  });

  it("reloads the graph once after a burst of refs and head events", () => {
    vi.useFakeTimers();
    getRepoStatus("/r");
    handleRepoChanged({ path: "/r", kind: "refs" });
    handleRepoChanged({ path: "/r", kind: "head" });
    handleRepoChanged({ path: "/r", kind: "refs" });
    vi.advanceTimersByTime(GRAPH_DEBOUNCE_MS + 1);
    expect(loadGraphFor).toHaveBeenCalledTimes(1);
    expect(loadGraphFor).toHaveBeenCalledWith("/r");
    expect(api.getStatus).toHaveBeenCalledTimes(1);
  });

  it("does not reload a graph that was never loaded", () => {
    vi.useFakeTimers();
    graph.meta = null;
    getRepoStatus("/r");
    handleRepoChanged({ path: "/r", kind: "head" });
    vi.advanceTimersByTime(GRAPH_DEBOUNCE_MS + 1);
    expect(loadGraphFor).not.toHaveBeenCalled();
  });

  it("ignores repositories that are not open", () => {
    vi.useFakeTimers();
    handleRepoChanged({ path: "/other", kind: "refs" });
    vi.advanceTimersByTime(GRAPH_DEBOUNCE_MS + 1);
    expect(api.getStatus).not.toHaveBeenCalled();
    expect(loadGraphFor).not.toHaveBeenCalled();
  });

  it("stops timers of pruned repositories", () => {
    vi.useFakeTimers();
    getRepoStatus("/r");
    handleRepoChanged({ path: "/r", kind: "refs" });
    pruneStatuses([]);
    vi.advanceTimersByTime(GRAPH_DEBOUNCE_MS + 1);
    expect(api.getStatus).not.toHaveBeenCalled();
    expect(loadGraphFor).not.toHaveBeenCalled();
  });
});
