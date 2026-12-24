import * as api from "#lib/api/ops.ts";
import {
  IDLE_STATE,
  IDLE_UNDO,
  type BranchToDelete,
  type DeleteResult,
  type ConflictSide,
  type ConflictVersions,
  type FastForward,
  type IgnoreKind,
  type OperationState,
  type OpResult,
  type QuickAction,
  type ResetMode,
  type TodoEntry,
  type UndoInfo,
} from "#lib/api/ops.ts";
import * as remoteApi from "#lib/api/remote.ts";
import type { NetworkOp } from "#lib/api/remote.ts";
import { errorMessage } from "#lib/api/repo.ts";
import * as stashApi from "#lib/api/stash.ts";
import * as submoduleApi from "#lib/api/submodule.ts";
import * as worktreeApi from "#lib/api/worktree.ts";
import type { WorktreeBranch } from "#lib/api/worktree.ts";
import { getExtras } from "#lib/stores/extras.svelte.ts";
import type { RepoChangedEvent } from "#lib/api/status.ts";
import { t, type MessageKey } from "#lib/i18n/index.ts";
import { askConfirm } from "#lib/stores/dialogs.svelte.ts";
import { holdGraphReloads, loadGraphFor, releaseGraphReloads } from "#lib/stores/graph.svelte.ts";
import { BUSY_SHOW_DELAY_MS, beginBusy } from "#lib/stores/busy.svelte.ts";
import { beginProgress, endProgress, markRefreshing } from "#lib/stores/progress.svelte.ts";
import { getRepoStatus } from "#lib/stores/status.svelte.ts";
import { getOrCreate } from "#lib/stores/registry.svelte.ts";

/** Wait after the last watcher event before re-reading the operation state. */
export const STATE_DEBOUNCE_MS = 200;

export interface OpError {
  kind: string;
  message: string;
}

/** Failure of the last operation, shown in the error panel until dismissed. */
export interface OpErrorInfo extends OpError {
  title: string;
  /** Extra button of the error panel (e.g. "Retry"). */
  action?: NoticeAction;
}

/** Button of a toast (e.g. "Redo" after an undo) or of the error panel. */
export interface NoticeAction {
  label: string;
  run: () => void;
}

interface GlobalState {
  /** Short success / info message (toast). */
  notice: string | null;
  noticeAction: NoticeAction | null;
  /** Non-blocking warning (toast), e.g. repeated auto-fetch failures. */
  warning: string | null;
  error: OpErrorInfo | null;
}

export const opsUi: GlobalState = $state({
  notice: null,
  noticeAction: null,
  warning: null,
  error: null,
});

export function warn(message: string): void {
  opsUi.warning = message;
}

export function dismissWarning(): void {
  opsUi.warning = null;
}

/** What the busy spinner of the toolbar belongs to. */
export type Activity = NetworkOp | "stash" | "pop";

export function notify(message: string, action: NoticeAction | null = null): void {
  opsUi.notice = message;
  opsUi.noticeAction = action;
}

export function dismissNotice(): void {
  opsUi.notice = null;
  opsUi.noticeAction = null;
}

export function dismissOpError(): void {
  opsUi.error = null;
}

export function toOpError(e: unknown): OpError {
  if (e && typeof e === "object" && "kind" in e && "message" in e) {
    const { kind, message } = e as { kind: unknown; message: unknown };
    return { kind: String(kind), message: String(message) };
  }
  return { kind: "other", message: errorMessage(e) };
}

export interface RunOptions {
  /** Translated name of the operation, used in the error title. */
  label: string;
  /** Toast shown when the operation succeeds. */
  success?: string | ((result: unknown) => string);
  /** Button shown in the success toast. */
  successAction?: NoticeAction;
  /** Replaces the generic conflicts toast. */
  conflictsMessage?: string;
  /**
   * Reruns the operation after a locked keychain. Network operations rerun `op` by default;
   * callers that do more around it pass their own.
   */
  retry?: () => void;
  /** Error kinds the caller handles itself (no error panel). */
  silentKinds?: string[];
  /** Toolbar button that shows a spinner; network ones also drive the progress bar. */
  activity?: Activity;
  /** Id the backend runs the operation under; makes the status bar offer to cancel it. */
  jobId?: string;
}

export interface RunOutcome {
  ok: boolean;
  conflicts: boolean;
  error: OpError | null;
}

const NOT_RUN: RunOutcome = { ok: false, conflicts: false, error: null };

function isNetworkActivity(activity: Activity | undefined): boolean {
  return activity === "fetch" || activity === "pull" || activity === "push";
}

function isOpResult(value: unknown): value is OpResult {
  return !!value && typeof value === "object" && "status" in value;
}

/** What a drag & drop menu entry does: optionally switch branch, then merge or rebase. */
export interface DropPlan {
  /** Branch to check out first, `null` when it is already the current one. */
  checkout: string | null;
  action: "merge" | "rebase";
  /** Ref merged into / rebased onto the (then) current branch. */
  ref: string;
}

/** Branch / commit operations and the operation in progress of one repository. */
/** The post-operation refresh is abandoned after this long, so the UI never stays busy. */
export const REFRESH_TIMEOUT_MS = 20_000;

/** Waits for `promise` at most `ms`; neither a rejection nor a timeout throws. */
export function settleWithin(promise: Promise<unknown>, ms: number): Promise<void> {
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, ms);
    const done = () => {
      clearTimeout(timer);
      resolve();
    };
    promise.then(done, done);
  });
}

export class RepoOps {
  readonly path: string;
  /** An operation is running. */
  busy = $state(false);
  /** Toolbar button the running operation belongs to. */
  activity = $state<Activity | null>(null);
  state = $state.raw<OperationState>(IDLE_STATE);
  /** What undo / redo would do right now. */
  undoInfo = $state.raw<UndoInfo>(IDLE_UNDO);

  /** File shown in the conflict view. */
  conflictFile = $state<string | null>(null);
  conflict = $state.raw<ConflictVersions | null>(null);
  conflictLoading = $state(false);
  conflictError = $state<string | null>(null);

  private stateTimer: ReturnType<typeof setTimeout> | undefined;
  private conflictGeneration = 0;

  constructor(path: string) {
    this.path = path;
  }

  /** A merge, rebase, cherry-pick or revert is waiting to be finished. */
  get inProgress(): boolean {
    return this.state.kind !== "none";
  }

  /** Actions that change history or the checkout must stay disabled. */
  get locked(): boolean {
    return this.busy || this.inProgress;
  }

  /** True once the operation state was requested at least once. */
  stateLoaded = false;

  async refreshState(): Promise<void> {
    this.stateLoaded = true;
    clearTimeout(this.stateTimer);
    try {
      this.state = await api.getOperationState(this.path);
    } catch {
      this.state = IDLE_STATE;
    }
    await Promise.all([this.syncConflictView(), this.refreshUndo()]);
  }

  async refreshUndo(): Promise<void> {
    try {
      this.undoInfo = await api.getUndoInfo(this.path);
    } catch {
      this.undoInfo = IDLE_UNDO;
    }
  }

  scheduleStateRefresh(delay = STATE_DEBOUNCE_MS): void {
    clearTimeout(this.stateTimer);
    this.stateTimer = setTimeout(() => void this.refreshState(), delay);
  }

  dispose(): void {
    clearTimeout(this.stateTimer);
  }

  /** Reloads refs, graph, working status and operation state after a change. */
  async refreshAll(): Promise<void> {
    await Promise.all([
      loadGraphFor(this.path).catch(() => {}),
      getRepoStatus(this.path).refresh(),
      getExtras(this.path)
        .refresh()
        .catch(() => {}),
      this.refreshState(),
    ]);
  }

  /**
   * Runs one operation with the busy flag, a toast on success, the error panel on
   * failure, and a refresh of everything that may have changed.
   */
  async run(op: () => Promise<unknown>, options: RunOptions): Promise<RunOutcome> {
    if (this.busy) return NOT_RUN;
    this.busy = true;
    this.activity = options.activity ?? null;
    const network = isNetworkActivity(options.activity);
    if (network) beginProgress(this.path, options.activity as NetworkOp);
    opsUi.error = null;
    const jobId = options.jobId;
    // The watcher fires while git rewrites refs; the refresh below covers it in one pass.
    holdGraphReloads(this.path);
    let endBusy = beginBusy(t("busy.running", { op: options.label }), {
      repo: this.path,
      cancel: jobId
        ? () => void remoteApi.cancelOperation(jobId).catch(() => undefined)
        : undefined,
    });
    try {
      const result = await op();
      const conflicts = isOpResult(result) && result.status === "conflicts";
      if (conflicts) notify(options.conflictsMessage ?? t("ops.conflicts"));
      else if (options.success) {
        const text =
          typeof options.success === "function" ? options.success(result) : options.success;
        notify(text, options.successAction ?? null);
      }
      return { ok: true, conflicts, error: null };
    } catch (e) {
      const error = toOpError(e);
      if (error.kind === "cancelled") {
        // The user asked for it: no error panel, just a short note.
        notify(t("ops.cancelled", { op: options.label }));
      } else if (!options.silentKinds?.includes(error.kind)) {
        opsUi.error = { ...error, title: t("ops.failed", { op: options.label }) };
        const retry = options.retry ?? (network ? () => void this.run(op, options) : undefined);
        if (error.kind === "secretStorage" && retry) {
          opsUi.error.action = { label: t("error.retry"), run: retry };
        }
      }
      return { ok: false, conflicts: false, error };
    } finally {
      try {
        // Git is done: say so, instead of leaving the old label up while the data reloads.
        if (network) markRefreshing(this.path);
        endBusy();
        endBusy = beginBusy(t("busy.refreshing"), {
          repo: this.path,
          now: Date.now() - BUSY_SHOW_DELAY_MS,
        });
        // A refresh that rejects or never settles must not pin the busy state.
        await settleWithin(this.refreshAll(), REFRESH_TIMEOUT_MS);
      } finally {
        if (network) endProgress(this.path);
        endBusy();
        releaseGraphReloads(this.path);
        this.busy = false;
        this.activity = null;
      }
    }
  }

  private label(key: MessageKey): string {
    return t(key);
  }

  // -- branches ------------------------------------------------------------

  checkout(name: string): Promise<RunOutcome> {
    return this.run(() => api.checkoutBranch(this.path, name), {
      label: this.label("ops.label.checkout"),
      success: t("ops.done.checkout", { name }),
    });
  }

  checkoutRemote(remoteRef: string): Promise<RunOutcome> {
    return this.run(() => api.checkoutRemoteBranch(this.path, remoteRef), {
      label: this.label("ops.label.checkout"),
      success: t("ops.done.checkout", { name: remoteRef }),
    });
  }

  checkoutCommit(sha: string): Promise<RunOutcome> {
    return this.run(() => api.checkoutCommit(this.path, sha), {
      label: this.label("ops.label.checkout"),
      success: t("ops.done.checkoutCommit", { sha: sha.slice(0, 7) }),
    });
  }

  createBranch(name: string, startPoint: string, checkout: boolean): Promise<RunOutcome> {
    return this.run(() => api.createBranch(this.path, name, startPoint, checkout), {
      label: this.label("ops.label.createBranch"),
      success: t("ops.done.createBranch", { name }),
    });
  }

  renameBranch(old: string, newName: string): Promise<RunOutcome> {
    return this.run(() => api.renameBranch(this.path, old, newName), {
      label: this.label("ops.label.rename"),
      success: t("ops.done.rename", { old, name: newName }),
    });
  }

  /** Deletes a local branch; offers to force when it is not fully merged. */
  async deleteBranch(name: string): Promise<RunOutcome> {
    const label = this.label("ops.label.delete");
    const outcome = await this.run(() => api.deleteBranch(this.path, name, false), {
      label,
      success: t("ops.done.deleteBranch", { name }),
      silentKinds: ["notFullyMerged"],
    });
    if (outcome.error?.kind !== "notFullyMerged") return outcome;
    const force = await askConfirm({
      title: t("ops.forceDelete.title"),
      message: t("ops.forceDelete.message", { name }),
      confirmLabel: t("ops.forceDelete.confirm"),
      danger: true,
    });
    if (!force) return outcome;
    return this.run(() => api.deleteBranch(this.path, name, true), {
      label,
      success: t("ops.done.deleteBranch", { name }),
    });
  }

  /** Batch deletion of the cleanup dialog; `null` when the call itself could not run. */
  async deleteBranches(base: string, branches: BranchToDelete[]): Promise<DeleteResult[] | null> {
    let results: DeleteResult[] | null = null;
    await this.run(async () => (results = await api.deleteBranches(this.path, base, branches)), {
      label: this.label("ops.label.delete"),
      success: () =>
        t("cleanup.done", { count: (results ?? []).filter((r) => r.failure === null).length }),
    });
    return results;
  }

  deleteRemoteBranch(remote: string, name: string): Promise<RunOutcome> {
    return this.run(() => api.deleteRemoteBranch(this.path, remote, name), {
      label: this.label("ops.label.deleteRemote"),
      success: t("ops.done.deleteRemote", { name: `${remote}/${name}` }),
    });
  }

  setUpstream(branch: string, upstream: string): Promise<RunOutcome> {
    return this.run(() => api.setUpstream(this.path, branch, upstream), {
      label: this.label("ops.label.upstream"),
      success: t("ops.done.upstream", { branch, upstream }),
    });
  }

  // -- tags ----------------------------------------------------------------

  createTag(name: string, sha: string, message?: string): Promise<RunOutcome> {
    return this.run(() => api.createTag(this.path, name, sha, message), {
      label: this.label("ops.label.tag"),
      success: t("ops.done.tag", { name }),
    });
  }

  deleteTag(name: string): Promise<RunOutcome> {
    return this.run(() => api.deleteTag(this.path, name), {
      label: this.label("ops.label.deleteTag"),
      success: t("ops.done.deleteTag", { name }),
    });
  }

  /** Detaches HEAD at the commit of a tag. */
  checkoutTag(name: string): Promise<RunOutcome> {
    return this.run(() => api.checkoutCommit(this.path, `refs/tags/${name}`), {
      label: this.label("ops.label.checkout"),
      success: t("ops.done.checkoutTag", { name }),
    });
  }

  pushTag(name: string): Promise<RunOutcome> {
    return this.run(() => remoteApi.pushTag(this.path, name), {
      label: this.label("ops.label.pushTag"),
      success: t("ops.done.pushTag", { name }),
      activity: "push",
    });
  }

  pushAllTags(): Promise<RunOutcome> {
    return this.run(() => remoteApi.pushAllTags(this.path), {
      label: this.label("ops.label.pushTag"),
      success: t("ops.done.pushAllTags"),
      activity: "push",
    });
  }

  deleteRemoteTag(name: string): Promise<RunOutcome> {
    return this.run(() => remoteApi.deleteRemoteTag(this.path, name), {
      label: this.label("ops.label.deleteRemoteTag"),
      success: t("ops.done.deleteRemoteTag", { name }),
      activity: "push",
    });
  }

  // -- .gitignore ----------------------------------------------------------

  /** Appends a pattern for `file` to `.gitignore`. */
  ignore(kind: IgnoreKind, file: string): Promise<RunOutcome> {
    return this.run(() => api.addToGitignore(this.path, kind, file), {
      label: this.label("ops.label.ignore"),
      success: t("ops.done.ignore"),
    });
  }

  // -- submodules and worktrees --------------------------------------------

  initUpdateSubmodule(submodule: string): Promise<RunOutcome> {
    return this.run(() => submoduleApi.initUpdateSubmodule(this.path, submodule), {
      label: this.label("ops.label.submodule"),
      success: t("ops.done.submoduleUpdated", { name: submodule }),
    });
  }

  updateSubmodule(submodule: string): Promise<RunOutcome> {
    return this.run(() => submoduleApi.updateSubmodule(this.path, submodule), {
      label: this.label("ops.label.submodule"),
      success: t("ops.done.submoduleUpdated", { name: submodule }),
    });
  }

  addWorktree(dir: string, branch: WorktreeBranch): Promise<RunOutcome> {
    return this.run(() => worktreeApi.addWorktree(this.path, dir, branch), {
      label: this.label("ops.label.worktree"),
      success: t("ops.done.worktreeAdded", { name: branch.name }),
    });
  }

  removeWorktree(worktree: string, force: boolean): Promise<RunOutcome> {
    return this.run(() => worktreeApi.removeWorktree(this.path, worktree, force), {
      label: this.label("ops.label.worktree"),
      success: t("ops.done.worktreeRemoved"),
    });
  }

  pruneWorktrees(): Promise<RunOutcome> {
    return this.run(() => worktreeApi.pruneWorktrees(this.path), {
      label: this.label("ops.label.worktree"),
      success: t("ops.done.worktreesPruned"),
    });
  }

  // -- commits -------------------------------------------------------------

  cherryPick(sha: string): Promise<RunOutcome> {
    return this.run(() => api.cherryPick(this.path, sha), {
      label: this.label("ops.label.cherryPick"),
      success: t("ops.done.cherryPick", { sha: sha.slice(0, 7) }),
    });
  }

  revert(sha: string): Promise<RunOutcome> {
    return this.run(() => api.revert(this.path, sha), {
      label: this.label("ops.label.revert"),
      success: t("ops.done.revert", { sha: sha.slice(0, 7) }),
    });
  }

  reset(sha: string, mode: ResetMode): Promise<RunOutcome> {
    return this.run(() => api.reset(this.path, sha, mode), {
      label: this.label("ops.label.reset"),
      success: t("ops.done.reset", { sha: sha.slice(0, 7), mode }),
    });
  }

  // -- merge and rebase ----------------------------------------------------

  merge(ref: string, ff: FastForward = "ff"): Promise<RunOutcome> {
    return this.execute({ checkout: null, action: "merge", ref }, ff);
  }

  rebase(onto: string): Promise<RunOutcome> {
    return this.execute({ checkout: null, action: "rebase", ref: onto });
  }

  /** Runs a merge or rebase, checking out the needed branch first. */
  execute(plan: DropPlan, ff: FastForward = "ff"): Promise<RunOutcome> {
    const merging = plan.action === "merge";
    return this.run(
      async () => {
        if (plan.checkout) await api.checkoutBranch(this.path, plan.checkout);
        return merging ? api.merge(this.path, plan.ref, ff) : api.rebase(this.path, plan.ref);
      },
      {
        label: this.label(merging ? "ops.label.merge" : "ops.label.rebase"),
        success: t(merging ? "ops.done.merge" : "ops.done.rebase", { name: plan.ref }),
      },
    );
  }

  // -- history editing ----------------------------------------------------

  /** Runs the interactive rebase of `base..HEAD` with the edited todo list. */
  rebaseInteractive(
    base: string | null,
    entries: TodoEntry[],
    autostash: boolean,
  ): Promise<RunOutcome> {
    return this.run(() => api.rebaseInteractive(this.path, base, entries, autostash), {
      label: this.label("ops.label.rebaseInteractive"),
      success: t("ops.done.rebaseInteractive"),
    });
  }

  /** Reword, squash, drop or move one commit of the current branch. */
  quickRewrite(
    sha: string,
    action: QuickAction,
    message: string | null,
    autostash: boolean,
  ): Promise<RunOutcome> {
    return this.run(() => api.quickRewrite(this.path, sha, action, message, autostash), {
      label: this.label("ops.label.rewrite"),
      success: t("ops.done.rewrite"),
    });
  }

  // -- undo / redo ---------------------------------------------------------

  undo(): Promise<RunOutcome> {
    return this.step("undo");
  }

  redo(): Promise<RunOutcome> {
    return this.step("redo");
  }

  /**
   * Moves the branch back (undo) or forward (redo) over the last operation GitPurr ran.
   * Uncommitted changes are kept; if they collide a hard reset is offered.
   */
  private async step(direction: "undo" | "redo"): Promise<RunOutcome> {
    const info = this.undoInfo;
    const entry = direction === "undo" ? info.undo : info.redo;
    if (!entry || this.locked) return NOT_RUN;
    const undoing = direction === "undo";
    const what = t(`undo.kind.${entry.kind}` as MessageKey);
    if (info.dirty && entry.keep) {
      const ok = await askConfirm({
        title: t("undo.dirty.title"),
        message: t("undo.dirty.message", { what }),
        confirmLabel: t(undoing ? "undo.confirm" : "undo.redo.confirm"),
      });
      if (!ok) return NOT_RUN;
    }
    const attempt = (force: boolean) =>
      this.run(() => (undoing ? api.undoLast : api.redoLast)(this.path, force), {
        label: t(undoing ? "undo.label" : "undo.redo.label"),
        success: t(undoing ? "undo.done" : "undo.redo.done", { what }),
        successAction: {
          label: t(undoing ? "undo.redo.action" : "undo.action"),
          run: () => void (undoing ? this.redo() : this.undo()),
        },
        silentKinds: force ? [] : ["dirtyWorktree"],
      });
    const outcome = await attempt(false);
    if (outcome.error?.kind !== "dirtyWorktree") return outcome;
    const force = await askConfirm({
      title: t("undo.hard.title"),
      message: t("undo.hard.message", { what }),
      confirmLabel: t("undo.hard.confirm"),
      danger: true,
    });
    return force ? attempt(true) : outcome;
  }

  // -- stash ---------------------------------------------------------------

  stashSave(
    message: string | null,
    includeUntracked: boolean,
    keepIndex: boolean,
    stagedOnly = false,
  ): Promise<RunOutcome> {
    return this.run(
      () => stashApi.stashSave(this.path, message, includeUntracked, keepIndex, stagedOnly),
      {
        label: this.label("ops.label.stash"),
        success: t("ops.done.stash"),
        activity: "stash",
      },
    );
  }

  /** Backs everything up in a stash, then resets the working tree to HEAD. */
  discardAll(includeUntracked: boolean): Promise<RunOutcome> {
    return this.run(() => stashApi.discardAllChanges(this.path, includeUntracked), {
      label: this.label("ops.label.discardAll"),
      success: (name) => t("ops.done.discardAll", { name: String(name) }),
      activity: "stash",
    });
  }

  stashApply(index: number): Promise<RunOutcome> {
    return this.run(() => stashApi.stashApply(this.path, index), {
      label: this.label("ops.label.stashApply"),
      success: t("ops.done.stashApply"),
    });
  }

  stashPop(index: number): Promise<RunOutcome> {
    return this.run(() => stashApi.stashPop(this.path, index), {
      label: this.label("ops.label.stashPop"),
      success: t("ops.done.stashPop"),
      activity: "pop",
    });
  }

  stashDrop(index: number): Promise<RunOutcome> {
    return this.run(() => stashApi.stashDrop(this.path, index), {
      label: this.label("ops.label.stashDrop"),
      success: t("ops.done.stashDrop"),
    });
  }

  stashBranch(index: number, branchName: string): Promise<RunOutcome> {
    return this.run(() => stashApi.stashBranch(this.path, index, branchName), {
      label: this.label("ops.label.stashBranch"),
      success: t("ops.done.createBranch", { name: branchName }),
    });
  }

  // -- remotes -------------------------------------------------------------

  addRemote(name: string, url: string): Promise<RunOutcome> {
    return this.run(() => remoteApi.addRemote(this.path, name, url), {
      label: this.label("ops.label.remote"),
      success: t("ops.done.remoteAdded", { name }),
    });
  }

  removeRemote(name: string): Promise<RunOutcome> {
    return this.run(() => remoteApi.removeRemote(this.path, name), {
      label: this.label("ops.label.remote"),
      success: t("ops.done.remoteRemoved", { name }),
    });
  }

  renameRemote(old: string, newName: string): Promise<RunOutcome> {
    return this.run(() => remoteApi.renameRemote(this.path, old, newName), {
      label: this.label("ops.label.remote"),
      success: t("ops.done.remoteRenamed", { old, name: newName }),
    });
  }

  setRemoteUrl(name: string, url: string): Promise<RunOutcome> {
    return this.run(() => remoteApi.setRemoteUrl(this.path, name, url), {
      label: this.label("ops.label.remote"),
      success: t("ops.done.remoteUrl", { name }),
    });
  }

  // -- operation in progress ----------------------------------------------

  continueOperation(): Promise<RunOutcome> {
    return this.run(() => api.continueOperation(this.path), {
      label: this.label("ops.label.continue"),
      success: t("ops.done.continue"),
    });
  }

  skipOperation(): Promise<RunOutcome> {
    return this.run(() => api.skipOperation(this.path), {
      label: this.label("ops.label.skip"),
      success: t("ops.done.skip"),
    });
  }

  abortOperation(): Promise<RunOutcome> {
    return this.run(() => api.abortOperation(this.path), {
      label: this.label("ops.label.abort"),
      success: t("ops.done.abort"),
    });
  }

  // -- conflicts -----------------------------------------------------------

  markResolved(paths: string[]): Promise<RunOutcome> {
    return this.run(() => api.markResolved(this.path, paths), {
      label: this.label("ops.label.resolve"),
      success: t("ops.done.resolved", { count: paths.length }),
    });
  }

  resolveWith(file: string, side: ConflictSide): Promise<RunOutcome> {
    return this.run(() => api.resolveWith(this.path, file, side), {
      label: this.label("ops.label.resolve"),
      success: t("ops.done.resolved", { count: 1 }),
    });
  }

  /** Writes the resolved content of `file` into the working tree (not staged). */
  saveConflict(file: string, content: string, announce = true): Promise<RunOutcome> {
    return this.run(() => api.saveConflictResolution(this.path, file, content), {
      label: this.label("ops.label.resolve"),
      success: announce ? t("conflict.saved") : undefined,
    });
  }

  /** Opens the conflict view for `file`. */
  async openConflict(file: string): Promise<void> {
    this.conflictFile = file;
    await this.loadConflict();
  }

  closeConflict(): void {
    this.conflictGeneration++;
    this.conflictFile = null;
    this.conflict = null;
    this.conflictError = null;
    this.conflictLoading = false;
  }

  private async loadConflict(): Promise<void> {
    const file = this.conflictFile;
    if (!file) return;
    const generation = ++this.conflictGeneration;
    this.conflictLoading = this.conflict === null;
    this.conflictError = null;
    try {
      const versions = await api.getConflictVersions(this.path, file);
      if (generation !== this.conflictGeneration) return;
      this.conflict = versions;
    } catch (e) {
      if (generation !== this.conflictGeneration) return;
      this.conflict = null;
      this.conflictError = errorMessage(e);
    } finally {
      if (generation === this.conflictGeneration) this.conflictLoading = false;
    }
  }

  /** Keeps the conflict view in sync: closes it when its file is no longer conflicted. */
  private async syncConflictView(): Promise<void> {
    const file = this.conflictFile;
    if (!file) return;
    if (!this.state.conflictedFiles.includes(file)) {
      this.closeConflict();
      return;
    }
    await this.loadConflict();
  }
}

// eslint-disable-next-line svelte/prefer-svelte-reactivity
const opsByRepo = new Map<string, RepoOps>();

export function getRepoOps(path: string): RepoOps {
  return getOrCreate(opsByRepo, path, () => new RepoOps(path));
}

/** Loads the operation state the first time a tab is shown. */
export function ensureOps(path: string): void {
  const ops = getRepoOps(path);
  // Other components (toolbar, status bar) may have created the ops first.
  if (!ops.stateLoaded) void ops.refreshState();
}

/** Reacts to a file watcher notification. */
export function handleOpsChanged(event: RepoChangedEvent): void {
  opsByRepo.get(event.path)?.scheduleStateRefresh();
  // Worktrees and submodule pointers move with refs and HEAD.
  if (event.kind === "refs" || event.kind === "head") getExtras(event.path).scheduleRefresh();
}

/** Drops state of repositories that are no longer open. */
export function pruneOps(openPaths: string[]): void {
  for (const path of [...opsByRepo.keys()]) {
    if (!openPaths.includes(path)) {
      opsByRepo.get(path)?.dispose();
      opsByRepo.delete(path);
    }
  }
}

/** Test helper. */
export function resetOps(): void {
  for (const ops of opsByRepo.values()) ops.dispose();
  opsByRepo.clear();
  opsUi.notice = null;
  opsUi.noticeAction = null;
  opsUi.warning = null;
  opsUi.error = null;
}
