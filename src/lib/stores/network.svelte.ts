import { merge as mergeApi } from "#lib/api/ops.ts";
import * as api from "#lib/api/remote.ts";
import type { ForceMode, PullMode } from "#lib/api/remote.ts";
import { t } from "#lib/i18n/index.ts";
import { askChoice, askConfirm } from "#lib/stores/dialogs.svelte.ts";
import { loadAccounts } from "#lib/stores/accounts.svelte.ts";
import { dialogForError } from "#lib/stores/neterrors.ts";
import { getRepoOps, type RunOutcome } from "#lib/stores/ops.svelte.ts";
import { prefs, type PullPref } from "#lib/stores/prefs.svelte.ts";
import { repos } from "#lib/stores/repos.svelte.ts";
import { pullRequestsAfterFetch } from "#lib/stores/pullrequests.svelte.ts";

/** When each repository was last fetched successfully (ms since epoch, this session). */
export const lastFetched: Record<string, number> = $state({});

/** A refused OAuth refresh marks the account on the backend: reload the accounts list. */
function syncAccountsOnReauth(outcome: RunOutcome): RunOutcome {
  if (outcome.error?.kind === "oauthReauth") void loadAccounts().catch(() => undefined);
  return outcome;
}

export function markFetched(path: string, at: number = Date.now()): void {
  lastFetched[path] = at;
  pullRequestsAfterFetch(path);
}

/** Pull mode forced by the settings; `null` lets git decide from its configuration. */
export function pullModeFromPref(pref: PullPref): PullMode | null {
  return pref === "config" ? null : pref;
}

function tabOf(path: string) {
  return repos.tabs.find((tab) => tab.id === path) ?? null;
}

/** Remote a new upstream would point to: `origin` when present, else the first one. */
export function defaultRemoteName(remotes: { name: string }[]): string {
  if (remotes.some((r) => r.name === "origin")) return "origin";
  return remotes[0]?.name ?? "origin";
}

function dialogContext(path: string, branch: string | null | undefined) {
  const tab = tabOf(path);
  const name = branch ?? tab?.info.head ?? "HEAD";
  return { branch: name, upstream: `${defaultRemoteName(tab?.remotes ?? [])}/${name}` };
}

export interface FetchOptions {
  /** Remote to fetch; every remote when omitted. */
  remote?: string | null;
  prune?: boolean;
}

export async function fetchAll(path: string, options: FetchOptions = {}): Promise<RunOutcome> {
  const remote = options.remote ?? null;
  const jobId = api.newJobId();
  const outcome = await getRepoOps(path).run(
    () => api.fetchRemote(path, remote, options.prune ?? prefs.fetchPrune, jobId),
    {
      label: t("ops.label.fetch"),
      success: t("ops.done.fetch", { name: remote ?? t("toolbar.fetch.all") }),
      activity: "fetch",
      jobId,
      retry: () => void fetchAll(path, options),
    },
  );
  if (outcome.ok) markFetched(path);
  return syncAccountsOnReauth(outcome);
}

/** Pulls the current branch; `mode` `undefined` uses the setting, `null` the git config. */
export async function pullCurrent(path: string, mode?: PullMode | null): Promise<RunOutcome> {
  const effective = mode === undefined ? pullModeFromPref(prefs.pullMode) : mode;
  const jobId = api.newJobId();
  const autostash = prefs.pullAutostash;
  const ops = getRepoOps(path);
  const outcome = await ops.run(() => api.pull(path, effective, autostash, jobId), {
    label: t("ops.label.pull"),
    success: t("ops.done.pull"),
    conflictsMessage: autostash ? t("ops.conflicts.autostash") : undefined,
    silentKinds: ["pullNeedsStrategy"],
    activity: "pull",
    jobId,
    retry: () => void pullCurrent(path, mode),
  });
  if (outcome.ok) markFetched(path);
  syncAccountsOnReauth(outcome);
  if (outcome.conflicts) {
    const first = ops.state.conflictedFiles[0];
    if (first) await ops.openConflict(first);
  }
  if (outcome.error?.kind === "pullNeedsStrategy") {
    const dialog = dialogForError("pullNeedsStrategy", dialogContext(path, null));
    const choice = dialog ? await askChoice(dialog) : null;
    if (choice === "merge" || choice === "rebase") return pullCurrent(path, choice);
  }
  return outcome;
}

export interface PushOptions {
  /** Remote to push to; the default remote of the branch when omitted. */
  remote?: string | null;
  branch?: string | null;
  setUpstream?: boolean;
  force?: ForceMode;
}

/** Pushes a branch, walking the user through the missing upstream and rejected pushes. */
export async function pushBranch(path: string, options: PushOptions = {}): Promise<RunOutcome> {
  const { branch = null, remote = null, setUpstream = false, force = "none" } = options;
  // `remote` is only sent when chosen, so the backend keeps picking the default one otherwise.
  const target = remote ? { branch, remote, setUpstream, force } : { branch, setUpstream, force };
  const jobId = api.newJobId();
  const outcome = await getRepoOps(path).run(() => api.push(path, target, jobId), {
    label: t("ops.label.push"),
    success: t("ops.done.push"),
    silentKinds: ["noUpstream", "pushRejected"],
    activity: "push",
    jobId,
    retry: () => void pushBranch(path, options),
  });
  syncAccountsOnReauth(outcome);
  const kind = outcome.error?.kind;
  if (kind !== "noUpstream" && kind !== "pushRejected") return outcome;
  const dialog = dialogForError(kind, dialogContext(path, branch));
  const choice = dialog ? await askChoice(dialog) : null;
  if (kind === "noUpstream" && choice === "setUpstream") {
    return pushBranch(path, { ...options, setUpstream: true });
  }
  if (kind === "pushRejected" && choice === "pull") {
    const pulled = await pullCurrent(path);
    return pulled.ok && !pulled.conflicts ? pushBranch(path, options) : pulled;
  }
  if (kind === "pushRejected" && choice === "force") {
    const ok = await askConfirm({
      title: t("net.force.title"),
      message: t("net.force.message", { branch: dialogContext(path, branch).branch }),
      confirmLabel: t("net.force.confirm"),
      danger: true,
    });
    if (ok) return pushBranch(path, { ...options, force: "withLease" });
  }
  return outcome;
}

/** Fetches `remote`, then merges its branch `fullName` into the current branch. */
export function pullRemoteBranch(path: string, remote: string, fullName: string) {
  const jobId = api.newJobId();
  return getRepoOps(path).run(
    async () => {
      await api.fetchRemote(path, remote, prefs.fetchPrune, jobId);
      markFetched(path);
      return mergeApi(path, fullName, "ff");
    },
    {
      label: t("ops.label.pull"),
      success: t("ops.done.merge", { name: fullName }),
      activity: "fetch",
      jobId,
    },
  );
}

/**
 * Background fetch of every remote: no spinner, no toast, no error panel. Returns whether it
 * succeeded, or `null` when it was skipped because another operation is running.
 */
export async function autoFetch(path: string): Promise<boolean | null> {
  if (getRepoOps(path).busy) return null;
  try {
    await api.fetchRemote(path, null, prefs.fetchPrune);
    markFetched(path);
    return true;
  } catch {
    return false;
  }
}

/** Test helper. */
export function resetNetwork(): void {
  for (const key of Object.keys(lastFetched)) delete lastFetched[key];
}
