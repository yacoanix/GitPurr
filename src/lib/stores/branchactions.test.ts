import { describe, expect, it, vi } from "vitest";
import type { LocalBranch } from "#lib/api/repo.ts";
import type { RunOutcome } from "#lib/stores/ops.svelte.ts";

vi.mock("#lib/api/repo.ts", () => ({ listRefs: vi.fn() }));
vi.mock("#lib/stores/ops.svelte.ts", () => ({ getRepoOps: vi.fn() }));
vi.mock("#lib/stores/network.svelte.ts", () => ({ pullCurrent: vi.fn() }));

import { findLocalFor, switchToRemoteAndPull, type SwitchPullDeps } from "./branchactions";

const ok: RunOutcome = { ok: true, conflicts: false, error: null };
const failed: RunOutcome = { ok: false, conflicts: false, error: { kind: "x", message: "m" } };

function branch(over: Partial<LocalBranch>): LocalBranch {
  return {
    name: "develop",
    sha: "a",
    isHead: false,
    upstream: "origin/develop",
    ahead: 0,
    behind: 0,
    ...over,
  };
}

function makeDeps(lists: LocalBranch[][], checkout: RunOutcome = ok) {
  const queue = [...lists];
  return {
    listLocal: vi.fn(async () => queue.shift() ?? lists[lists.length - 1]),
    checkout: vi.fn(async () => checkout),
    checkoutRemote: vi.fn(async () => ok),
    pull: vi.fn(async () => ok),
  } satisfies SwitchPullDeps;
}

describe("findLocalFor", () => {
  it("prefers the tracking branch with the same name, then any tracking, then same name", () => {
    const a = branch({ name: "x", upstream: "origin/develop" });
    const b = branch({ name: "develop", upstream: "origin/develop" });
    expect(findLocalFor([a, b], "origin/develop")).toBe(b);
    expect(findLocalFor([a], "origin/develop")).toBe(a);
    const c = branch({ name: "develop", upstream: null });
    expect(findLocalFor([c], "origin/develop")).toBe(c);
    expect(findLocalFor([], "origin/develop")).toBeNull();
  });
});

describe("switchToRemoteAndPull", () => {
  it("creates a tracking branch when no local one exists, without pulling", async () => {
    const deps = makeDeps([[]]);
    await switchToRemoteAndPull("/r", "origin/develop", deps);
    expect(deps.checkoutRemote).toHaveBeenCalledWith("/r", "origin/develop");
    expect(deps.checkout).not.toHaveBeenCalled();
    expect(deps.pull).not.toHaveBeenCalled();
  });

  it("checks out a non-HEAD branch and pulls when behind", async () => {
    const deps = makeDeps([[branch({})], [branch({ isHead: true, behind: 2 })]]);
    await switchToRemoteAndPull("/r", "origin/develop", deps);
    expect(deps.checkout).toHaveBeenCalledWith("/r", "develop");
    expect(deps.pull).toHaveBeenCalledTimes(1);
  });

  it("only switches when the remote is not ahead", async () => {
    const deps = makeDeps([[branch({ ahead: 3 })], [branch({ isHead: true, ahead: 3 })]]);
    await switchToRemoteAndPull("/r", "origin/develop", deps);
    expect(deps.checkout).toHaveBeenCalled();
    expect(deps.pull).not.toHaveBeenCalled();
  });

  it("stops before pulling when the checkout fails", async () => {
    const deps = makeDeps([[branch({ behind: 2 })]], failed);
    await switchToRemoteAndPull("/r", "origin/develop", deps);
    expect(deps.pull).not.toHaveBeenCalled();
  });

  it("just pulls when the branch is already HEAD and behind", async () => {
    const deps = makeDeps([[branch({ isHead: true, behind: 1 })]]);
    await switchToRemoteAndPull("/r", "origin/develop", deps);
    expect(deps.checkout).not.toHaveBeenCalled();
    expect(deps.pull).toHaveBeenCalledTimes(1);
  });

  it("does nothing more when HEAD is up to date", async () => {
    const deps = makeDeps([[branch({ isHead: true })]]);
    await switchToRemoteAndPull("/r", "origin/develop", deps);
    expect(deps.pull).not.toHaveBeenCalled();
  });
});
