import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("$lib/api/ops", async (importOriginal) => {
  const actual = await importOriginal<typeof import("$lib/api/ops")>();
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
  };
});
vi.mock("$lib/api/repo", () => ({
  errorMessage: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));
vi.mock("$lib/stores/graph.svelte", () => ({ loadGraphFor: vi.fn(async () => {}) }));
const statusRefresh = vi.fn(async () => {});
vi.mock("$lib/stores/status.svelte", () => ({
  getRepoStatus: vi.fn(() => ({ refresh: statusRefresh })),
}));
vi.mock("$lib/stores/dialogs.svelte", () => ({ askConfirm: vi.fn() }));

import * as api from "$lib/api/ops";
import { setLocale } from "$lib/i18n";
import { askConfirm } from "$lib/stores/dialogs.svelte";
import { loadGraphFor } from "$lib/stores/graph.svelte";
import { getRepoOps, opsUi, resetOps } from "./ops.svelte";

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
