import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("#lib/api/remote.ts", () => ({
  pushTag: vi.fn(),
  pushAllTags: vi.fn(),
  deleteRemoteTag: vi.fn(),
}));
vi.mock("#lib/api/stash.ts", () => ({}));
vi.mock("#lib/api/submodule.ts", () => ({
  listSubmodules: vi.fn(),
  initUpdateSubmodule: vi.fn(),
  updateSubmodule: vi.fn(),
}));
vi.mock("#lib/api/worktree.ts", () => ({
  listWorktrees: vi.fn(),
  addWorktree: vi.fn(),
  removeWorktree: vi.fn(),
  pruneWorktrees: vi.fn(),
}));
vi.mock("#lib/api/ops.ts", async (importOriginal) => {
  const actual = await importOriginal<typeof import("#lib/api/ops.ts")>();
  return {
    ...actual,
    checkoutCommit: vi.fn(),
    addToGitignore: vi.fn(),
    getOperationState: vi.fn(),
    getUndoInfo: vi.fn(),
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
vi.mock("#lib/stores/status.svelte.ts", () => ({
  getRepoStatus: vi.fn(() => ({ refresh: vi.fn(async () => {}) })),
}));
vi.mock("#lib/stores/dialogs.svelte.ts", () => ({ askConfirm: vi.fn() }));

import * as opsApi from "#lib/api/ops.ts";
import * as remoteApi from "#lib/api/remote.ts";
import * as submoduleApi from "#lib/api/submodule.ts";
import * as worktreeApi from "#lib/api/worktree.ts";
import type { SubmoduleInfo } from "#lib/api/submodule.ts";
import type { WorktreeInfo } from "#lib/api/worktree.ts";
import { setLocale } from "#lib/i18n/index.ts";
import { getExtras, pruneExtras, resetExtras } from "./extras.svelte";
import { getRepoOps, opsUi, resetOps } from "./ops.svelte";

const sub = (path: string): SubmoduleInfo => ({
  name: path,
  path,
  absPath: `/r/${path}`,
  url: null,
  recordedSha: "a",
  checkedOutSha: "a",
  state: "upToDate",
});

const wt = (path: string, isMain = false): WorktreeInfo => ({
  path,
  branch: "main",
  headSha: "a",
  isMain,
  isCurrent: isMain,
  locked: false,
  lockReason: null,
  prunable: false,
});

beforeEach(() => {
  setLocale("en");
  resetOps();
  resetExtras();
  vi.mocked(submoduleApi.listSubmodules).mockReset().mockResolvedValue([]);
  vi.mocked(worktreeApi.listWorktrees).mockReset().mockResolvedValue([]);
  vi.mocked(opsApi.getOperationState).mockReset().mockResolvedValue(opsApi.IDLE_STATE);
  vi.mocked(opsApi.getUndoInfo).mockReset().mockResolvedValue(opsApi.IDLE_UNDO);
});

describe("RepoExtras", () => {
  it("loads submodules and worktrees", async () => {
    vi.mocked(submoduleApi.listSubmodules).mockResolvedValue([sub("libs/dep")]);
    vi.mocked(worktreeApi.listWorktrees).mockResolvedValue([wt("/r", true), wt("/w")]);
    const extras = getExtras("/r");
    await extras.refresh();
    expect(extras.submodules.map((s) => s.path)).toEqual(["libs/dep"]);
    expect(extras.worktrees.map((w) => w.path)).toEqual(["/r", "/w"]);
  });

  it("shows a failing list as empty without losing the other one", async () => {
    vi.mocked(submoduleApi.listSubmodules).mockRejectedValue(new Error("boom"));
    vi.mocked(worktreeApi.listWorktrees).mockResolvedValue([wt("/r", true)]);
    const extras = getExtras("/r");
    await extras.refresh();
    expect(extras.submodules).toEqual([]);
    expect(extras.worktrees).toHaveLength(1);
  });

  it("drops stale responses", async () => {
    let release: (v: SubmoduleInfo[]) => void = () => {};
    vi.mocked(submoduleApi.listSubmodules)
      .mockImplementationOnce(() => new Promise<SubmoduleInfo[]>((r) => (release = r)))
      .mockResolvedValue([sub("new")]);
    const extras = getExtras("/r");
    const first = extras.refresh();
    await extras.refresh();
    release([sub("old")]);
    await first;
    expect(extras.submodules.map((s) => s.path)).toEqual(["new"]);
  });

  it("forgets closed repositories", () => {
    const a = getExtras("/a");
    getExtras("/b");
    pruneExtras(["/b"]);
    expect(getExtras("/a")).not.toBe(a);
  });
});

describe("tag, ignore, submodule and worktree operations", () => {
  it("checks a tag out as a detached HEAD", async () => {
    vi.mocked(opsApi.checkoutCommit).mockResolvedValue();
    const outcome = await getRepoOps("/r").checkoutTag("v1");
    expect(outcome.ok).toBe(true);
    expect(opsApi.checkoutCommit).toHaveBeenCalledWith("/r", "refs/tags/v1");
    expect(opsUi.notice).toContain("v1");
  });

  it("pushes and deletes tags with the push spinner", async () => {
    vi.mocked(remoteApi.pushTag).mockResolvedValue();
    vi.mocked(remoteApi.pushAllTags).mockResolvedValue();
    vi.mocked(remoteApi.deleteRemoteTag).mockResolvedValue();
    const ops = getRepoOps("/r");
    await ops.pushTag("v1");
    expect(remoteApi.pushTag).toHaveBeenCalledWith("/r", "v1");
    await ops.pushAllTags();
    expect(remoteApi.pushAllTags).toHaveBeenCalledWith("/r");
    await ops.deleteRemoteTag("v1");
    expect(remoteApi.deleteRemoteTag).toHaveBeenCalledWith("/r", "v1");
  });

  it("reports a failing tag push in the error panel", async () => {
    vi.mocked(remoteApi.pushTag).mockRejectedValue({ kind: "auth", message: "denied" });
    const outcome = await getRepoOps("/r").pushTag("v1");
    expect(outcome.error?.kind).toBe("auth");
    expect(opsUi.error?.message).toBe("denied");
  });

  it("appends to .gitignore", async () => {
    vi.mocked(opsApi.addToGitignore).mockResolvedValue("*.log");
    await getRepoOps("/r").ignore("extension", "a/b.log");
    expect(opsApi.addToGitignore).toHaveBeenCalledWith("/r", "extension", "a/b.log");
    expect(opsUi.notice).toBe("Added to .gitignore");
  });

  it("initializes, updates, adds, removes and prunes", async () => {
    vi.mocked(submoduleApi.initUpdateSubmodule).mockResolvedValue();
    vi.mocked(submoduleApi.updateSubmodule).mockResolvedValue();
    vi.mocked(worktreeApi.addWorktree).mockResolvedValue();
    vi.mocked(worktreeApi.removeWorktree).mockResolvedValue();
    vi.mocked(worktreeApi.pruneWorktrees).mockResolvedValue();
    const ops = getRepoOps("/r");
    await ops.initUpdateSubmodule("libs/dep");
    expect(submoduleApi.initUpdateSubmodule).toHaveBeenCalledWith("/r", "libs/dep");
    await ops.updateSubmodule("libs/dep");
    expect(submoduleApi.updateSubmodule).toHaveBeenCalledWith("/r", "libs/dep");
    await ops.addWorktree("/w", { kind: "new", name: "feat", start: null });
    expect(worktreeApi.addWorktree).toHaveBeenCalledWith("/r", "/w", {
      kind: "new",
      name: "feat",
      start: null,
    });
    await ops.removeWorktree("/w", true);
    expect(worktreeApi.removeWorktree).toHaveBeenCalledWith("/r", "/w", true);
    await ops.pruneWorktrees();
    expect(worktreeApi.pruneWorktrees).toHaveBeenCalledWith("/r");
  });

  it("refreshes the sidebar lists after an operation", async () => {
    vi.mocked(worktreeApi.addWorktree).mockResolvedValue();
    vi.mocked(worktreeApi.listWorktrees).mockResolvedValue([wt("/r", true), wt("/w")]);
    await getRepoOps("/r").addWorktree("/w", { kind: "existing", name: "dev" });
    expect(getExtras("/r").worktrees).toHaveLength(2);
  });
});
