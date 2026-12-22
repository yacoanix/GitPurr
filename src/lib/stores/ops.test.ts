import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("#lib/api/ops.ts", async (importOriginal) => {
  const actual = await importOriginal<typeof import("#lib/api/ops.ts")>();
  return {
    ...actual,
    checkoutBranch: vi.fn(),
    merge: vi.fn(),
    rebase: vi.fn(),
    deleteBranch: vi.fn(),
    getOperationState: vi.fn(),
    getConflictVersions: vi.fn(),
    continueOperation: vi.fn(),
    abortOperation: vi.fn(),
    getUndoInfo: vi.fn(),
    undoLast: vi.fn(),
    redoLast: vi.fn(),
    rebaseInteractive: vi.fn(),
    quickRewrite: vi.fn(),
  };
});
vi.mock("#lib/api/repo.ts", () => ({
  errorMessage: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));
vi.mock("#lib/stores/graph.svelte.ts", () => ({
  loadGraphFor: vi.fn(async () => {}),
  holdGraphReloads: vi.fn(),
  releaseGraphReloads: vi.fn(),
}));
const statusRefresh = vi.fn(async () => {});
vi.mock("#lib/stores/status.svelte.ts", () => ({
  getRepoStatus: vi.fn(() => ({ refresh: statusRefresh })),
}));
vi.mock("#lib/stores/dialogs.svelte.ts", () => ({ askConfirm: vi.fn() }));

import * as api from "#lib/api/ops.ts";
import { setLocale } from "#lib/i18n/index.ts";
import { askConfirm } from "#lib/stores/dialogs.svelte.ts";
import { loadGraphFor } from "#lib/stores/graph.svelte.ts";
import { REFRESH_TIMEOUT_MS, ensureOps, getRepoOps, opsUi, resetOps } from "./ops.svelte";

const idle = api.IDLE_STATE;
const mergeState: api.OperationState = {
  kind: "merge",
  conflictedFiles: ["a.txt"],
  head: "main",
  onto: "feature",
};

beforeEach(() => {
  setLocale("en");
  resetOps();
  statusRefresh.mockClear();
  vi.mocked(loadGraphFor).mockClear();
  vi.mocked(api.getOperationState).mockReset().mockResolvedValue(idle);
  vi.mocked(api.checkoutBranch).mockReset().mockResolvedValue();
  vi.mocked(api.merge).mockReset().mockResolvedValue({ status: "ok" });
  vi.mocked(api.rebase).mockReset().mockResolvedValue({ status: "ok" });
  vi.mocked(api.deleteBranch).mockReset().mockResolvedValue();
  vi.mocked(api.continueOperation).mockReset().mockResolvedValue({ status: "ok" });
  vi.mocked(api.abortOperation).mockReset().mockResolvedValue();
  vi.mocked(api.getUndoInfo).mockReset().mockResolvedValue(api.IDLE_UNDO);
  vi.mocked(api.undoLast).mockReset().mockResolvedValue({ kind: "commit" });
  vi.mocked(api.redoLast).mockReset().mockResolvedValue({ kind: "commit" });
  vi.mocked(api.rebaseInteractive).mockReset().mockResolvedValue({ status: "ok" });
  vi.mocked(api.quickRewrite).mockReset().mockResolvedValue({ status: "ok" });
  vi.mocked(api.getConflictVersions).mockReset();
  vi.mocked(askConfirm).mockReset();
});

describe("run", () => {
  it("refreshes graph, status and operation state after success and shows a toast", async () => {
    const ops = getRepoOps("/r");
    const outcome = await ops.checkout("dev");
    expect(outcome).toEqual({ ok: true, conflicts: false, error: null });
    expect(api.checkoutBranch).toHaveBeenCalledWith("/r", "dev");
    expect(loadGraphFor).toHaveBeenCalledWith("/r");
    expect(statusRefresh).toHaveBeenCalled();
    expect(api.getOperationState).toHaveBeenCalledWith("/r");
    expect(opsUi.notice).toBe("Checked out dev");
    expect(opsUi.error).toBeNull();
    expect(ops.busy).toBe(false);
  });

  it("is busy while running and ignores concurrent operations", async () => {
    let release: () => void = () => {};
    vi.mocked(api.checkoutBranch).mockReturnValueOnce(new Promise<void>((r) => (release = r)));
    const ops = getRepoOps("/r");
    const first = ops.checkout("a");
    expect(ops.busy).toBe(true);
    expect(ops.locked).toBe(true);
    const second = await ops.checkout("b");
    expect(second.ok).toBe(false);
    expect(api.checkoutBranch).toHaveBeenCalledTimes(1);
    release();
    await first;
    expect(ops.busy).toBe(false);
  });

  it("opens the error panel with the backend message on failure and still refreshes", async () => {
    vi.mocked(api.checkoutBranch).mockRejectedValueOnce({
      kind: "dirtyWorktree",
      message: "local changes would be overwritten",
    });
    const ops = getRepoOps("/r");
    const outcome = await ops.checkout("dev");
    expect(outcome.ok).toBe(false);
    expect(outcome.error?.kind).toBe("dirtyWorktree");
    expect(opsUi.error).toEqual({
      kind: "dirtyWorktree",
      message: "local changes would be overwritten",
      title: "Checkout failed",
    });
    expect(opsUi.notice).toBeNull();
    expect(loadGraphFor).toHaveBeenCalled();
    expect(ops.busy).toBe(false);
  });

  it("wraps non-AppError rejections", async () => {
    vi.mocked(api.checkoutBranch).mockRejectedValueOnce("plain failure");
    await getRepoOps("/r").checkout("dev");
    expect(opsUi.error?.message).toBe("plain failure");
    expect(opsUi.error?.kind).toBe("other");
  });
});

describe("run busy state", () => {
  it("clears busy when the refresh rejects", async () => {
    statusRefresh.mockRejectedValueOnce(new Error("boom"));
    const ops = getRepoOps("/r");
    const out = await ops.run(async () => {}, { label: "x" });
    expect(out.ok).toBe(true);
    expect(ops.busy).toBe(false);
    expect(ops.activity).toBeNull();
  });

  it("clears busy when the refresh never settles", async () => {
    vi.useFakeTimers();
    try {
      statusRefresh.mockImplementationOnce(() => new Promise<void>(() => {}));
      const ops = getRepoOps("/r");
      const running = ops.run(async () => {}, { label: "x" });
      await vi.advanceTimersByTimeAsync(REFRESH_TIMEOUT_MS + 100);
      await running;
      expect(ops.busy).toBe(false);
      // A later operation is not silently skipped.
      const next = await ops.run(async () => {}, { label: "y" });
      expect(next.ok).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("conflicts", () => {
  it("reports the conflicts status, loads the operation state and warns", async () => {
    vi.mocked(api.merge).mockResolvedValueOnce({ status: "conflicts" });
    vi.mocked(api.getOperationState).mockResolvedValue(mergeState);
    const ops = getRepoOps("/r");
    const outcome = await ops.merge("feature");
    expect(outcome).toEqual({ ok: true, conflicts: true, error: null });
    expect(ops.state).toEqual(mergeState);
    expect(ops.inProgress).toBe(true);
    expect(ops.locked).toBe(true);
    expect(opsUi.notice).toContain("conflicts");
    expect(opsUi.error).toBeNull();
  });

  it("returns to idle after the operation is continued", async () => {
    vi.mocked(api.getOperationState).mockResolvedValue(mergeState);
    const ops = getRepoOps("/r");
    await ops.refreshState();
    expect(ops.inProgress).toBe(true);
    vi.mocked(api.getOperationState).mockResolvedValue(idle);
    await ops.continueOperation();
    expect(api.continueOperation).toHaveBeenCalledWith("/r");
    expect(ops.inProgress).toBe(false);
  });

  it("closes the conflict view when its file is no longer conflicted", async () => {
    vi.mocked(api.getOperationState).mockResolvedValue(mergeState);
    vi.mocked(api.getConflictVersions).mockResolvedValue({
      base: "b",
      ours: "o",
      theirs: "t",
      merged: "<<<<<<<",
      isBinary: false,
    });
    const ops = getRepoOps("/r");
    await ops.refreshState();
    await ops.openConflict("a.txt");
    expect(ops.conflict?.ours).toBe("o");
    vi.mocked(api.getOperationState).mockResolvedValue({ ...mergeState, conflictedFiles: [] });
    await ops.refreshState();
    expect(ops.conflictFile).toBeNull();
    expect(ops.conflict).toBeNull();
  });
});

describe("drag and drop plans", () => {
  it("checks the target out before merging", async () => {
    const order: string[] = [];
    vi.mocked(api.checkoutBranch).mockImplementation(async () => void order.push("checkout"));
    vi.mocked(api.merge).mockImplementation(async () => {
      order.push("merge");
      return { status: "ok" };
    });
    await getRepoOps("/r").execute({ checkout: "main", action: "merge", ref: "feature" });
    expect(order).toEqual(["checkout", "merge"]);
    expect(api.merge).toHaveBeenCalledWith("/r", "feature", "ff");
    expect(loadGraphFor).toHaveBeenCalledTimes(1);
  });

  it("rebases without checkout when the branch is already current", async () => {
    await getRepoOps("/r").execute({ checkout: null, action: "rebase", ref: "main" });
    expect(api.checkoutBranch).not.toHaveBeenCalled();
    expect(api.rebase).toHaveBeenCalledWith("/r", "main");
  });

  it("does not merge when the checkout fails", async () => {
    vi.mocked(api.checkoutBranch).mockRejectedValueOnce({ kind: "dirtyWorktree", message: "x" });
    await getRepoOps("/r").execute({ checkout: "main", action: "merge", ref: "feature" });
    expect(api.merge).not.toHaveBeenCalled();
    expect(opsUi.error?.title).toBe("Merge failed");
  });
});

describe("deleteBranch", () => {
  it("offers to force when the branch is not fully merged", async () => {
    vi.mocked(api.deleteBranch).mockRejectedValueOnce({
      kind: "notFullyMerged",
      message: "not fully merged",
    });
    vi.mocked(askConfirm).mockResolvedValue(true);
    const outcome = await getRepoOps("/r").deleteBranch("wip");
    expect(outcome.ok).toBe(true);
    expect(api.deleteBranch).toHaveBeenNthCalledWith(1, "/r", "wip", false);
    expect(api.deleteBranch).toHaveBeenNthCalledWith(2, "/r", "wip", true);
    expect(opsUi.error).toBeNull();
  });

  it("keeps the branch when the force prompt is declined", async () => {
    vi.mocked(api.deleteBranch).mockRejectedValueOnce({
      kind: "notFullyMerged",
      message: "not fully merged",
    });
    vi.mocked(askConfirm).mockResolvedValue(false);
    await getRepoOps("/r").deleteBranch("wip");
    expect(api.deleteBranch).toHaveBeenCalledTimes(1);
    expect(opsUi.error).toBeNull();
  });

  it("shows other failures in the error panel without asking", async () => {
    vi.mocked(api.deleteBranch).mockRejectedValueOnce({ kind: "git", message: "nope" });
    await getRepoOps("/r").deleteBranch("wip");
    expect(askConfirm).not.toHaveBeenCalled();
    expect(opsUi.error?.message).toBe("nope");
  });
});

describe("history editing", () => {
  it("runs the interactive rebase and the quick actions", async () => {
    const ops = getRepoOps("/r");
    const entries: api.TodoEntry[] = [{ sha: "a".repeat(40), action: "pick", message: null }];
    const out = await ops.rebaseInteractive("b".repeat(40), entries, true);
    expect(out.ok).toBe(true);
    expect(api.rebaseInteractive).toHaveBeenCalledWith("/r", "b".repeat(40), entries, true);
    await ops.quickRewrite("c".repeat(40), "drop", null, false);
    expect(api.quickRewrite).toHaveBeenCalledWith("/r", "c".repeat(40), "drop", null, false);
  });

  it("surfaces a failed rebase in the error panel", async () => {
    vi.mocked(api.rebaseInteractive).mockRejectedValue({ kind: "git", message: "boom" });
    const out = await getRepoOps("/r").rebaseInteractive(null, [], false);
    expect(out.ok).toBe(false);
    expect(opsUi.error?.message).toBe("boom");
  });
});

describe("undo and redo", () => {
  const step = (keep: boolean): api.JournalEntryInfo => ({
    kind: "rebase",
    branch: "main",
    target: "t".repeat(40),
    keep,
  });

  it("loads the undo info with the operation state", async () => {
    vi.mocked(api.getUndoInfo).mockResolvedValue({ undo: step(true), redo: null, dirty: false });
    const ops = getRepoOps("/r");
    await ops.refreshState();
    expect(ops.undoInfo.undo?.kind).toBe("rebase");
  });

  it("does nothing without an undo step", async () => {
    const out = await getRepoOps("/r").undo();
    expect(out.ok).toBe(false);
    expect(api.undoLast).not.toHaveBeenCalled();
  });

  it("undoes, then offers a Redo button in the toast", async () => {
    vi.mocked(api.getUndoInfo).mockResolvedValue({ undo: step(true), redo: null, dirty: false });
    const ops = getRepoOps("/r");
    await ops.refreshUndo();
    const out = await ops.undo();
    expect(out.ok).toBe(true);
    expect(api.undoLast).toHaveBeenCalledWith("/r", false);
    expect(opsUi.noticeAction?.label).toBe("Redo");
    vi.mocked(api.getUndoInfo).mockResolvedValue({ undo: null, redo: step(true), dirty: false });
    await ops.refreshUndo();
    opsUi.noticeAction?.run();
    await vi.waitFor(() => expect(api.redoLast).toHaveBeenCalledWith("/r", false));
  });

  it("asks before undoing over uncommitted changes and respects a refusal", async () => {
    vi.mocked(api.getUndoInfo).mockResolvedValue({ undo: step(true), redo: null, dirty: true });
    const ops = getRepoOps("/r");
    await ops.refreshUndo();
    vi.mocked(askConfirm).mockResolvedValue(false);
    const out = await ops.undo();
    expect(out.ok).toBe(false);
    expect(askConfirm).toHaveBeenCalledOnce();
    expect(api.undoLast).not.toHaveBeenCalled();
  });

  it("does not ask for soft undos even when the tree is dirty", async () => {
    vi.mocked(api.getUndoInfo).mockResolvedValue({ undo: step(false), redo: null, dirty: true });
    const ops = getRepoOps("/r");
    await ops.refreshUndo();
    await ops.undo();
    expect(askConfirm).not.toHaveBeenCalled();
    expect(api.undoLast).toHaveBeenCalledWith("/r", false);
  });

  it("offers a hard undo when the changes collide, and forces it once confirmed", async () => {
    vi.mocked(api.getUndoInfo).mockResolvedValue({ undo: step(true), redo: null, dirty: false });
    const ops = getRepoOps("/r");
    await ops.refreshUndo();
    vi.mocked(api.undoLast)
      .mockRejectedValueOnce({ kind: "dirtyWorktree", message: "collides" })
      .mockResolvedValueOnce({ kind: "rebase" });
    vi.mocked(askConfirm).mockResolvedValue(true);
    const out = await ops.undo();
    expect(out.ok).toBe(true);
    expect(opsUi.error).toBeNull();
    expect(vi.mocked(api.undoLast).mock.calls.map((c) => c[1])).toEqual([false, true]);
  });

  it("keeps the changes when the hard undo is declined", async () => {
    vi.mocked(api.getUndoInfo).mockResolvedValue({ undo: step(true), redo: null, dirty: false });
    const ops = getRepoOps("/r");
    await ops.refreshUndo();
    vi.mocked(api.undoLast).mockRejectedValue({ kind: "dirtyWorktree", message: "collides" });
    vi.mocked(askConfirm).mockResolvedValue(false);
    const out = await ops.undo();
    expect(out.ok).toBe(false);
    expect(api.undoLast).toHaveBeenCalledTimes(1);
  });
});

describe("ensureOps", () => {
  it("loads the operation state when another consumer created the ops first", async () => {
    vi.mocked(api.getOperationState).mockResolvedValue(mergeState);
    const ops = getRepoOps("/r"); // e.g. the toolbar of a restored tab
    expect(ops.state.kind).toBe("none");
    ensureOps("/r");
    await vi.waitFor(() => expect(ops.state.kind).toBe("merge"));
  });

  it("does not refresh twice", async () => {
    getRepoOps("/r");
    ensureOps("/r");
    ensureOps("/r");
    await vi.waitFor(() => expect(api.getOperationState).toHaveBeenCalledTimes(1));
  });
});
