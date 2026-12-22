import type { LocalBranch } from "#lib/api/repo.ts";
import { listRefs } from "#lib/api/repo.ts";
import type { RunOutcome } from "#lib/stores/ops.svelte.ts";
import { getRepoOps } from "#lib/stores/ops.svelte.ts";
import { pullCurrent } from "#lib/stores/network.svelte.ts";

/** Side effects of {@link switchToRemoteAndPull}, injectable for tests. */
export interface SwitchPullDeps {
  listLocal: (path: string) => Promise<LocalBranch[]>;
  checkout: (path: string, name: string) => Promise<RunOutcome>;
  checkoutRemote: (path: string, remoteRef: string) => Promise<RunOutcome>;
  pull: (path: string) => Promise<RunOutcome>;
}

const defaultDeps: SwitchPullDeps = {
  listLocal: async (path) => (await listRefs(path)).local,
  checkout: (path, name) => getRepoOps(path).checkout(name),
  checkoutRemote: (path, remoteRef) => getRepoOps(path).checkoutRemote(remoteRef),
  pull: (path) => pullCurrent(path),
};

/** Local branch that tracks `remoteRef`, preferring the one with the same short name. */
export function findLocalFor(local: LocalBranch[], remoteRef: string): LocalBranch | null {
  const shortName = remoteRef.slice(remoteRef.indexOf("/") + 1);
  const tracking = local.filter((b) => b.upstream === remoteRef);
  return (
    tracking.find((b) => b.name === shortName) ??
    tracking[0] ??
    local.find((b) => b.name === shortName) ??
    null
  );
}

/**
 * Double click on a remote branch: switches to its local branch (creating a tracking one when
 * missing) and pulls when the remote is ahead. Never stashes: a failed checkout stops here.
 */
export async function switchToRemoteAndPull(
  path: string,
  remoteRef: string,
  deps: SwitchPullDeps = defaultDeps,
): Promise<void> {
  const local = findLocalFor(await deps.listLocal(path), remoteRef);
  if (!local) {
    await deps.checkoutRemote(path, remoteRef);
    return;
  }
  if (!local.isHead) {
    const outcome = await deps.checkout(path, local.name);
    if (!outcome.ok) return;
  }
  // Re-read after the switch so ahead/behind reflect the checked-out branch.
  const after = findLocalFor(await deps.listLocal(path), remoteRef);
  if (after && after.behind > 0) await deps.pull(path);
}
