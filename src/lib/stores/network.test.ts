import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("#lib/api/remote.ts", () => ({
  newJobId: vi.fn(() => "job-1"),
  cancelOperation: vi.fn(async () => true),
  fetchRemote: vi.fn(),
  pull: vi.fn(),
  push: vi.fn(),
  addRemote: vi.fn(),
  removeRemote: vi.fn(),
  renameRemote: vi.fn(),
  setRemoteUrl: vi.fn(),
}));
vi.mock("#lib/api/stash.ts", () => ({
  stashSave: vi.fn(),
  stashApply: vi.fn(),
  stashPop: vi.fn(),
  stashDrop: vi.fn(),
  stashBranch: vi.fn(),
}));
vi.mock("#lib/api/ops.ts", async (importOriginal) => {
  const actual = await importOriginal<typeof import("#lib/api/ops.ts")>();
  return { ...actual, merge: vi.fn(), getOperationState: vi.fn() };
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
vi.mock("#lib/stores/dialogs.svelte.ts", () => ({ askConfirm: vi.fn(), askChoice: vi.fn() }));
vi.mock("#lib/stores/repos.svelte.ts", () => ({
  repos: {
    tabs: [{ id: "/r", info: { head: "feature" }, remotes: [{ name: "up" }, { name: "origin" }] }],
  },
}));

import * as ops from "#lib/api/ops.ts";
import * as api from "#lib/api/remote.ts";
import * as stashApi from "#lib/api/stash.ts";
import { setLocale } from "#lib/i18n/index.ts";
import { askChoice, askConfirm } from "#lib/stores/dialogs.svelte.ts";
import {
  autoFetch,
  defaultRemoteName,
  fetchAll,
  lastFetched,
  pullCurrent,
  pullModeFromPref,
  pullRemoteBranch,
  pushBranch,
  resetNetwork,
} from "./network.svelte";
import { busyState } from "./busy.svelte";
import { getRepoOps, opsUi, resetOps } from "./ops.svelte";
import { prefs } from "./prefs.svelte";
import { progressFor, resetProgress } from "./progress.svelte";

const err = (kind: string) => ({ kind, message: kind });

beforeEach(() => {
  setLocale("en");
  resetOps();
  resetNetwork();
  resetProgress();
  prefs.pullMode = "config";
  prefs.fetchPrune = false;
  vi.mocked(api.fetchRemote).mockReset().mockResolvedValue();
  vi.mocked(api.pull).mockReset().mockResolvedValue({ status: "ok" });
  vi.mocked(api.push).mockReset().mockResolvedValue();
  vi.mocked(ops.merge).mockReset().mockResolvedValue({ status: "ok" });
  vi.mocked(ops.getOperationState).mockReset().mockResolvedValue(ops.IDLE_STATE);
  vi.mocked(askChoice).mockReset();
  vi.mocked(askConfirm).mockReset();
});

describe("helpers", () => {
  it("maps the pull preference to the backend mode", () => {
    expect(pullModeFromPref("config")).toBeNull();
    expect(pullModeFromPref("rebase")).toBe("rebase");
  });

  it("prefers origin as the default remote", () => {
    expect(defaultRemoteName([{ name: "up" }, { name: "origin" }])).toBe("origin");
    expect(defaultRemoteName([{ name: "up" }])).toBe("up");
    expect(defaultRemoteName([])).toBe("origin");
  });
});

describe("fetch", () => {
  it("fetches every remote, records the time and shows the progress state while running", async () => {
    let during: ReturnType<typeof progressFor> = null;
    vi.mocked(api.fetchRemote).mockImplementation(async () => {
      during = progressFor("/r");
    });
    const outcome = await fetchAll("/r", { prune: true });
    expect(outcome.ok).toBe(true);
    expect(api.fetchRemote).toHaveBeenCalledWith("/r", null, true, "job-1");
    expect(during).toMatchObject({ op: "fetch" });
    expect(progressFor("/r")).toBeNull();
    expect(lastFetched["/r"]).toBeGreaterThan(0);
    expect(getRepoOps("/r").activity).toBeNull();
  });

  it("does not record a fetch that failed", async () => {
    vi.mocked(api.fetchRemote).mockRejectedValue(err("auth"));
    const outcome = await fetchAll("/r", { remote: "origin" });
    expect(outcome.ok).toBe(false);
    expect(lastFetched["/r"]).toBeUndefined();
    expect(opsUi.error?.kind).toBe("auth");
  });

  it("offers a cancel button while running and treats the cancellation quietly", async () => {
    let cancel: (() => void) | undefined;
    vi.mocked(api.fetchRemote).mockImplementation(async () => {
      cancel = busyState.entries[0]?.cancel;
      cancel?.();
      throw err("cancelled");
    });
    const outcome = await fetchAll("/r");
    expect(cancel).toBeTypeOf("function");
    expect(api.cancelOperation).toHaveBeenCalledWith("job-1");
    expect(outcome.ok).toBe(false);
    expect(outcome.error?.kind).toBe("cancelled");
    expect(opsUi.error).toBeNull();
    expect(opsUi.notice).toBe("Fetch cancelled");
    expect(lastFetched["/r"]).toBeUndefined();
    expect(busyState.entries).toHaveLength(0);
  });
});

describe("pull", () => {
  it("uses the preferred mode and lets git decide for the config preference", async () => {
    await pullCurrent("/r");
    expect(api.pull).toHaveBeenLastCalledWith("/r", null, true, "job-1");
    prefs.pullMode = "merge";
    await pullCurrent("/r");
    expect(api.pull).toHaveBeenLastCalledWith("/r", "merge", true, "job-1");
    await pullCurrent("/r", "rebase");
    expect(api.pull).toHaveBeenLastCalledWith("/r", "rebase", true, "job-1");
  });

  it("asks for a strategy when the pull needs one and retries with it", async () => {
    vi.mocked(api.pull).mockRejectedValueOnce(err("pullNeedsStrategy"));
    vi.mocked(askChoice).mockResolvedValue("rebase");
    const outcome = await pullCurrent("/r");
    expect(outcome.ok).toBe(true);
    expect(api.pull).toHaveBeenCalledTimes(2);
    expect(api.pull).toHaveBeenLastCalledWith("/r", "rebase", true, "job-1");
    expect(opsUi.error).toBeNull();
  });

  it("stops when the strategy dialog is cancelled", async () => {
    vi.mocked(api.pull).mockRejectedValueOnce(err("pullNeedsStrategy"));
    vi.mocked(askChoice).mockResolvedValue(null);
    await pullCurrent("/r");
    expect(api.pull).toHaveBeenCalledTimes(1);
  });

  it("passes the autostash preference", async () => {
    prefs.pullAutostash = false;
    await pullCurrent("/r", "merge");
    expect(api.pull).toHaveBeenLastCalledWith("/r", "merge", false, "job-1");
    prefs.pullAutostash = true;
  });

  it("opens the first conflicted file after a pull with conflicts", async () => {
    vi.mocked(api.pull).mockResolvedValue({ status: "conflicts" });
    const repoOps = getRepoOps("/r");
    const open = vi.spyOn(repoOps, "openConflict").mockResolvedValue();
    vi.mocked(ops.getOperationState).mockResolvedValue({
      ...ops.IDLE_STATE,
      conflictedFiles: ["a.txt", "b.txt"],
    });
    await pullCurrent("/r", "merge");
    expect(open).toHaveBeenCalledWith("a.txt");
  });

  it("reports conflicts from a pull", async () => {
    vi.mocked(api.pull).mockResolvedValue({ status: "conflicts" });
    const outcome = await pullCurrent("/r", "merge");
    expect(outcome.conflicts).toBe(true);
  });
});

describe("push", () => {
  it("pushes the current branch", async () => {
    await pushBranch("/r");
    expect(api.push).toHaveBeenCalledWith(
      "/r",
      {
        branch: null,
        setUpstream: false,
        force: "none",
      },
      "job-1",
    );
  });

  it("offers to set the upstream to origin/<branch> and pushes again", async () => {
    vi.mocked(api.push).mockRejectedValueOnce(err("noUpstream"));
    vi.mocked(askChoice).mockResolvedValue("setUpstream");
    await pushBranch("/r");
    const dialog = vi.mocked(askChoice).mock.calls[0][0];
    expect(dialog.message).toContain("origin/feature");
    expect(api.push).toHaveBeenLastCalledWith(
      "/r",
      {
        branch: null,
        setUpstream: true,
        force: "none",
      },
      "job-1",
    );
    expect(opsUi.error).toBeNull();
  });

  it("pulls first after a rejection and pushes again when the pull succeeds", async () => {
    vi.mocked(api.push).mockRejectedValueOnce(err("pushRejected"));
    vi.mocked(askChoice).mockResolvedValue("pull");
    await pushBranch("/r");
    expect(api.pull).toHaveBeenCalledTimes(1);
    expect(api.push).toHaveBeenCalledTimes(2);
  });

  it("does not push again when the pull stopped on conflicts", async () => {
    vi.mocked(api.push).mockRejectedValueOnce(err("pushRejected"));
    vi.mocked(askChoice).mockResolvedValue("pull");
    vi.mocked(api.pull).mockResolvedValue({ status: "conflicts" });
    await pushBranch("/r");
    expect(api.push).toHaveBeenCalledTimes(1);
  });

  it("force pushes with lease only after confirmation", async () => {
    vi.mocked(api.push).mockRejectedValueOnce(err("pushRejected"));
    vi.mocked(askChoice).mockResolvedValue("force");
    vi.mocked(askConfirm).mockResolvedValue(false);
    await pushBranch("/r");
    expect(api.push).toHaveBeenCalledTimes(1);

    vi.mocked(api.push).mockReset().mockRejectedValueOnce(err("pushRejected"));
    vi.mocked(api.push).mockResolvedValue();
    vi.mocked(askConfirm).mockResolvedValue(true);
    await pushBranch("/r");
    expect(vi.mocked(askConfirm).mock.calls.at(-1)?.[0].danger).toBe(true);
    expect(api.push).toHaveBeenLastCalledWith(
      "/r",
      {
        branch: null,
        setUpstream: false,
        force: "withLease",
      },
      "job-1",
    );
  });

  it("shows other errors in the panel", async () => {
    vi.mocked(api.push).mockRejectedValue(err("auth"));
    await pushBranch("/r");
    expect(askChoice).not.toHaveBeenCalled();
    expect(opsUi.error?.kind).toBe("auth");
  });
});

describe("locked keychain", () => {
  it.each([
    ["fetch", () => fetchAll("/r", { remote: "origin" }), () => api.fetchRemote],
    ["pull", () => pullCurrent("/r", "rebase"), () => api.pull],
    ["push", () => pushBranch("/r", { setUpstream: true }), () => api.push],
    [
      "pull of a remote branch",
      () => pullRemoteBranch("/r", "origin", "origin/dev"),
      () => api.fetchRemote,
    ],
  ])("offers to retry the same %s", async (_name, start, command) => {
    const mock = vi.mocked(command() as typeof api.fetchRemote);
    mock.mockRejectedValueOnce(err("secretStorage"));
    await start();
    expect(opsUi.error?.action?.label).toBe("Retry");

    opsUi.error?.action?.run();
    await vi.waitFor(() => expect(mock).toHaveBeenCalledTimes(2));
    await vi.waitFor(() => expect(getRepoOps("/r").busy).toBe(false));
    // Same arguments, apart from the job id.
    expect(mock.mock.calls[1].slice(0, 3)).toEqual(mock.mock.calls[0].slice(0, 3));
    expect(opsUi.error).toBeNull();
  });

  it("offers no retry for other errors", async () => {
    vi.mocked(api.fetchRemote).mockRejectedValue(err("auth"));
    await fetchAll("/r");
    expect(opsUi.error?.action).toBeUndefined();
  });

  it("stays silent in the background fetch", async () => {
    vi.mocked(api.fetchRemote).mockRejectedValue(err("secretStorage"));
    expect(await autoFetch("/r")).toBe(false);
    expect(opsUi.error).toBeNull();
    expect(opsUi.warning).toBeNull();
  });
});

describe("prune on fetch setting", () => {
  it("prunes when the setting is on, unless the call says otherwise", async () => {
    prefs.fetchPrune = true;
    await fetchAll("/r");
    expect(api.fetchRemote).toHaveBeenLastCalledWith("/r", null, true, "job-1");
    await fetchAll("/r", { prune: false });
    expect(api.fetchRemote).toHaveBeenLastCalledWith("/r", null, false, "job-1");
    await autoFetch("/r");
    expect(api.fetchRemote).toHaveBeenLastCalledWith("/r", null, true);
    await pullRemoteBranch("/r", "origin", "origin/dev");
    expect(api.fetchRemote).toHaveBeenLastCalledWith("/r", "origin", true, "job-1");
  });
});

describe("pull a remote branch into the current one", () => {
  it("fetches that remote and merges the branch", async () => {
    await pullRemoteBranch("/r", "origin", "origin/dev");
    expect(api.fetchRemote).toHaveBeenCalledWith("/r", "origin", false, "job-1");
    expect(ops.merge).toHaveBeenCalledWith("/r", "origin/dev", "ff");
  });
});

describe("autoFetch", () => {
  it("fetches silently and records the time", async () => {
    expect(await autoFetch("/r")).toBe(true);
    expect(lastFetched["/r"]).toBeGreaterThan(0);
    expect(opsUi.notice).toBeNull();
  });

  it("swallows errors without any message", async () => {
    vi.mocked(api.fetchRemote).mockRejectedValue(err("auth"));
    expect(await autoFetch("/r")).toBe(false);
    expect(opsUi.error).toBeNull();
    expect(opsUi.notice).toBeNull();
  });

  it("is skipped while another operation runs", async () => {
    const ops = getRepoOps("/r");
    ops.busy = true;
    expect(await autoFetch("/r")).toBeNull();
    expect(api.fetchRemote).not.toHaveBeenCalled();
  });
});

describe("stash operations", () => {
  it("save, apply, pop, drop and branch go through the stash api with the toolbar activity", async () => {
    const o = getRepoOps("/r");
    vi.mocked(stashApi.stashSave).mockResolvedValue();
    vi.mocked(stashApi.stashPop).mockResolvedValue({ status: "conflicts" });
    vi.mocked(stashApi.stashApply).mockResolvedValue({ status: "ok" });
    await o.stashSave("wip", true, false);
    expect(stashApi.stashSave).toHaveBeenCalledWith("/r", "wip", true, false, false);
    const popped = await o.stashPop(0);
    expect(popped.conflicts).toBe(true);
    await o.stashApply(2);
    expect(stashApi.stashApply).toHaveBeenCalledWith("/r", 2);
    await o.stashDrop(1);
    expect(stashApi.stashDrop).toHaveBeenCalledWith("/r", 1);
    await o.stashBranch(0, "b");
    expect(stashApi.stashBranch).toHaveBeenCalledWith("/r", 0, "b");
  });

  it("reports an empty stash save as an error", async () => {
    vi.mocked(stashApi.stashSave).mockRejectedValue(err("nothingToStash"));
    const outcome = await getRepoOps("/r").stashSave(null, false, false);
    expect(outcome.error?.kind).toBe("nothingToStash");
  });
});
