/* Sets here are immutable snapshots stored in $state.raw, never mutated in place. */
/* eslint-disable svelte/prefer-svelte-reactivity */
import type { FileChange, FileDiff } from "#lib/api/diff.ts";
import { errorMessage } from "#lib/api/repo.ts";
import {
  applyPatchSelection,
  discardFiles,
  getStatus,
  getWorkingDiff,
  removeIndexLock,
  stageAll,
  stageFiles,
  unstageAll,
  unstageFiles,
  type PatchSelection,
  type RepoChangedEvent,
  type WorkingStatus,
} from "#lib/api/status.ts";
import { errorKind } from "#lib/components/common/clone.ts";
import { t, type MessageKey } from "#lib/i18n/index.ts";
import { askConfirm } from "#lib/stores/dialogs.svelte.ts";
import { getGraph, graphReloadsHeld, loadGraphFor } from "#lib/stores/graph.svelte.ts";
import { beginBusy } from "#lib/stores/busy.svelte.ts";
import { encodingFor } from "#lib/stores/encoding.svelte.ts";
import { diffContextLines, prefs } from "#lib/stores/prefs.svelte.ts";
import { repos } from "#lib/stores/repos.svelte.ts";
import { getOrCreate } from "#lib/stores/registry.svelte.ts";

/** Wait after the last watcher event before re-reading the status. */
export const REFRESH_DEBOUNCE_MS = 150;
/** Wait after the last refs/head event before reloading the graph. */
export const GRAPH_DEBOUNCE_MS = 400;

/** The working file whose diff is displayed. */
export interface WorkingFileRef {
  path: string;
  staged: boolean;
}

type JobKind = "stage" | "unstage" | "stageAll" | "unstageAll" | "discard" | "patch";

interface JobOptions {
  kind: JobKind;
  /** Identifies an idempotent action: a second click while it runs reuses it. */
  key?: string;
  /** Queued jobs of the same group are dropped when a newer one arrives. */
  group?: string;
  optimistic?: () => void;
}

interface Job extends JobOptions {
  run: () => Promise<void>;
  resolve: (ok: boolean) => void;
  /** Resolves with the outcome as soon as this job itself finished (before the refresh). */
  done: Promise<boolean>;
  resolveRun?: (ok: boolean) => void;
}

/** `status` as it will look once `files` were staged (or unstaged). */
export function moveFiles(
  status: WorkingStatus,
  files: FileChange[],
  toStaged: boolean,
): WorkingStatus {
  const paths = new Set(pathsOf(files));
  const from = toStaged ? status.unstaged : status.staged;
  const to = toStaged ? status.staged : status.unstaged;
  const moved = from.filter((f) => paths.has(f.path));
  if (moved.length === 0) return status;
  const movedPaths = new Set(moved.map((f) => f.path));
  const stay = from.filter((f) => !movedPaths.has(f.path));
  const target = [...to.filter((f) => !movedPaths.has(f.path)), ...moved].sort((a, b) =>
    a.path < b.path ? -1 : a.path > b.path ? 1 : 0,
  );
  return toStaged
    ? { ...status, staged: target, unstaged: stay }
    : { ...status, staged: stay, unstaged: target };
}

/** Every path a stage/unstage of `files` must touch (renames include the old path). */
export function pathsOf(files: FileChange[]): string[] {
  const out = new Set<string>();
  for (const f of files) {
    out.add(f.path);
    if (f.oldPath) out.add(f.oldPath);
  }
  return [...out];
}

/** Number of distinct changed paths shown by the WIP row. */
export function changedCount(status: WorkingStatus | null): number {
  if (!status) return 0;
  const set = new Set<string>();
  for (const f of status.staged) set.add(f.path);
  for (const f of status.unstaged) set.add(f.path);
  for (const p of status.conflicted) set.add(p);
  return set.size;
}

/** A status read running longer than this is considered lost and no longer blocks refreshes. */
const STALE_READ_MS = 30_000;

/** Working tree status, selected file and its diff for one repository. */
export class RepoStatus {
  readonly path: string;
  status = $state.raw<WorkingStatus | null>(null);
  loading = $state(false);
  error = $state<string | null>(null);
  /** An action (stage, discard, ...) is running or queued. */
  busy = $state(false);
  /** Kind of the most recently queued action while `busy` (for button spinners). */
  pendingKind = $state<string | null>(null);

  /** The file shown in the diff view. */
  selection = $state.raw<WorkingFileRef | null>(null);
  diff = $state.raw<FileDiff | null>(null);
  diffLoading = $state(false);
  diffError = $state<string | null>(null);
  diffOpen = $state(false);

  /** Multi-selection per side (paths). */
  checkedUnstaged = $state.raw<ReadonlySet<string>>(new Set());
  checkedStaged = $state.raw<ReadonlySet<string>>(new Set());

  private generation = 0;
  private jobs: Job[] = [];
  private current: Job | null = null;
  private draining = false;
  private reading: Promise<void> | null = null;
  private readingSince = 0;
  private readAgain = false;
  private diffGeneration = 0;
  private refreshTimer: ReturnType<typeof setTimeout> | undefined;
  private graphTimer: ReturnType<typeof setTimeout> | undefined;

  constructor(path: string) {
    this.path = path;
  }

  get staged(): FileChange[] {
    return this.status?.staged ?? [];
  }

  get unstaged(): FileChange[] {
    return this.status?.unstaged ?? [];
  }

  get conflicted(): string[] {
    return this.status?.conflicted ?? [];
  }

  get count(): number {
    return changedCount(this.status);
  }

  get hasChanges(): boolean {
    return this.count > 0;
  }

  get selectedChange(): FileChange | null {
    const sel = this.selection;
    if (!sel) return null;
    const list = sel.staged ? this.staged : this.unstaged;
    return list.find((f) => f.path === sel.path) ?? null;
  }

  /** Files of the side being viewed (for previous/next navigation). */
  get sideFiles(): FileChange[] {
    return this.selection?.staged ? this.staged : this.unstaged;
  }

  get fileIndex(): number {
    const sel = this.selection;
    return sel ? this.sideFiles.findIndex((f) => f.path === sel.path) : -1;
  }

  /**
   * Re-reads the status; keeps the selected file (following it to the other side) and its diff.
   * Single flight: calls made while a read is running (or while our own writes are queued)
   * coalesce into one trailing read, so bursts of watcher events never pile up requests.
   */
  refresh(): Promise<void> {
    clearTimeout(this.refreshTimer);
    // The queue ends with its own refresh; a read now would only show a half-done state.
    if (this.busy) return Promise.resolve();
    // A read that never settled (a hung backend call) is dropped so later refreshes can run.
    if (this.reading && Date.now() - this.readingSince > STALE_READ_MS) this.reading = null;
    if (this.reading) {
      this.readAgain = true;
      return this.reading;
    }
    this.readingSince = Date.now();
    const reading = this.readLoop().finally(() => {
      if (this.reading === reading) this.reading = null;
    });
    this.reading = reading;
    return reading;
  }

  private async readLoop(): Promise<void> {
    do {
      this.readAgain = false;
      await this.readOnce();
    } while (this.readAgain && !this.busy);
    if (!this.busy && this.selection) await this.loadDiff();
  }

  private async readOnce(): Promise<void> {
    const generation = ++this.generation;
    this.loading = true;
    try {
      const status = await getStatus(this.path);
      // A newer read is queued or a write started: this answer is already stale.
      if (generation !== this.generation || this.readAgain) return;
      this.status = status;
      this.error = null;
      this.pruneChecked();
      this.reconcileSelection();
    } catch (e) {
      if (generation === this.generation) this.error = errorMessage(e);
    } finally {
      if (generation === this.generation) this.loading = false;
    }
  }

  /** Debounced `refresh()` for bursts of watcher events. */
  scheduleRefresh(delay = REFRESH_DEBOUNCE_MS): void {
    clearTimeout(this.refreshTimer);
    this.refreshTimer = setTimeout(() => void this.refresh(), delay);
  }

  /** Debounced graph + refs reload (HEAD or refs moved). */
  scheduleGraphReload(delay = GRAPH_DEBOUNCE_MS): void {
    clearTimeout(this.graphTimer);
    this.graphTimer = setTimeout(() => {
      // An operation in progress reloads everything itself when it ends.
      if (graphReloadsHeld(this.path)) return;
      if (getGraph(this.path).meta) void loadGraphFor(this.path);
    }, delay);
  }

  dispose(): void {
    clearTimeout(this.refreshTimer);
    clearTimeout(this.graphTimer);
  }

  private pruneChecked(): void {
    const keep = (set: ReadonlySet<string>, files: FileChange[]) => {
      const paths = new Set(files.map((f) => f.path));
      const next = [...set].filter((p) => paths.has(p));
      return next.length === set.size ? set : new Set(next);
    };
    this.checkedStaged = keep(this.checkedStaged, this.staged);
    this.checkedUnstaged = keep(this.checkedUnstaged, this.unstaged);
  }

  private reconcileSelection(): void {
    const sel = this.selection;
    if (!sel) return;
    const inSide = (staged: boolean) =>
      (staged ? this.staged : this.unstaged).some((f) => f.path === sel.path);
    if (inSide(sel.staged)) return;
    if (inSide(!sel.staged)) {
      this.selection = { path: sel.path, staged: !sel.staged };
      return;
    }
    this.selection = null;
    this.diff = null;
    this.diffOpen = false;
  }

  /** Selects a file and loads its working diff; `open` shows the diff view. */
  async selectFile(path: string, staged: boolean, open = true): Promise<void> {
    this.selection = { path, staged };
    if (open) this.diffOpen = true;
    await this.loadDiff();
  }

  private async loadDiff(): Promise<void> {
    const sel = this.selection;
    if (!sel) return;
    const generation = ++this.diffGeneration;
    this.diffLoading = this.diff === null || this.diff.path !== sel.path;
    this.diffError = null;
    try {
      const diff = await getWorkingDiff(
        this.path,
        sel.path,
        sel.staged,
        prefs.diffIgnoreWhitespace,
        diffContextLines(),
        encodingFor(this.path, sel.path),
      );
      if (generation !== this.diffGeneration) return;
      this.diff = diff;
    } catch (e) {
      if (generation !== this.diffGeneration) return;
      // The file may have just been staged or reverted; the next status refresh reconciles.
      this.diff = null;
      this.diffError = errorMessage(e);
    } finally {
      if (generation === this.diffGeneration) this.diffLoading = false;
    }
  }

  /** Reloads the open diff, e.g. after the whitespace option changed. */
  async reloadDiff(): Promise<void> {
    if (this.selection) await this.loadDiff();
  }

  closeDiff(): void {
    this.diffOpen = false;
  }

  /** Selects the previous (-1) or next (1) file of the viewed side. */
  async stepFile(direction: -1 | 1): Promise<void> {
    const files = this.sideFiles;
    const current = this.fileIndex;
    const next = current < 0 ? 0 : current + direction;
    if (next < 0 || next >= files.length || !this.selection) return;
    await this.selectFile(files[next].path, this.selection.staged);
  }

  /**
   * Queues a write. Writes of one repository run strictly one after another and the status is
   * read once after the whole burst, so rapid clicks never stack refreshes. `replaces` drops
   * queued jobs of that group (only the latest of several "all" clicks matters).
   */
  private act(run: () => Promise<void>, job: JobOptions): Promise<boolean> {
    if (job.key && this.current?.key === job.key && this.jobs.length === 0) {
      // Same idempotent action is already running: reuse it instead of queueing a copy.
      return this.current.done;
    }
    return new Promise<boolean>((resolve) => {
      if (job.group) {
        this.jobs = this.jobs.filter((j) => {
          if (j.group !== job.group) return true;
          j.resolve(false);
          return false;
        });
      }
      job.optimistic?.();
      this.jobs.push({ ...job, run, resolve, done: Promise.resolve(false) });
      this.busy = true;
      this.pendingKind = job.key ?? job.kind;
      // A read that started before this write would show the old state.
      this.generation++;
      void this.drain();
    });
  }

  private async drain(): Promise<void> {
    if (this.draining) return;
    this.draining = true;
    const results: Array<[Job, boolean]> = [];
    try {
      for (let next = this.jobs.shift(); next; next = this.jobs.shift()) {
        const job: Job = next;
        const end = beginBusy(t(`staging.busy.${job.kind}` as MessageKey), { repo: this.path });
        this.current = job;
        job.done = new Promise<boolean>((r) => (job.resolveRun = r));
        const ok = await this.execute(job.run);
        job.resolveRun?.(ok);
        end();
        results.push([job, ok]);
      }
    } finally {
      this.current = null;
      this.draining = false;
      this.busy = false;
      this.pendingKind = null;
    }
    await this.refresh();
    for (const [job, ok] of results) job.resolve(ok);
  }

  private async execute(run: () => Promise<void>): Promise<boolean> {
    try {
      try {
        await run();
      } catch (e) {
        if (errorKind(e) !== "indexLocked") throw e;
        // The backend already retried; offer to remove a stale lock (never done automatically).
        const remove = await askConfirm({
          title: t("staging.lock.title"),
          message: t("staging.lock.message"),
          confirmLabel: t("staging.lock.confirm"),
          danger: true,
        });
        if (!remove) throw e;
        await removeIndexLock(this.path);
        await run();
      }
      return true;
    } catch (e) {
      repos.error = errorMessage(e);
      return false;
    }
  }

  /** Shows `files` on the other side right away; the next status read reconciles. */
  private moveOptimistically(files: FileChange[], toStaged: boolean): void {
    if (!this.status) return;
    this.status = moveFiles(this.status, files, toStaged);
    this.pruneChecked();
    this.reconcileSelection();
  }

  stage(files: FileChange[]): Promise<boolean> {
    return this.act(() => stageFiles(this.path, pathsOf(files)), {
      kind: "stage",
      optimistic: () => this.moveOptimistically(files, true),
    });
  }

  unstage(files: FileChange[]): Promise<boolean> {
    return this.act(() => unstageFiles(this.path, pathsOf(files)), {
      kind: "unstage",
      optimistic: () => this.moveOptimistically(files, false),
    });
  }

  stageAllFiles(): Promise<boolean> {
    return this.act(() => stageAll(this.path), {
      kind: "stageAll",
      key: "stageAll",
      group: "all",
      optimistic: () => this.moveOptimistically(this.unstaged, true),
    });
  }

  unstageAllFiles(): Promise<boolean> {
    return this.act(() => unstageAll(this.path), {
      kind: "unstageAll",
      key: "unstageAll",
      group: "all",
      optimistic: () => this.moveOptimistically(this.staged, false),
    });
  }

  discard(files: FileChange[]): Promise<boolean> {
    return this.act(() => discardFiles(this.path, pathsOf(files)), { kind: "discard" });
  }

  /** Stage / unstage / discard a hunk or lines of the file shown in the diff view. */
  applyPatch(selection: PatchSelection): Promise<boolean> {
    const encoding = selection.encoding ?? encodingFor(this.path, selection.filePath);
    return this.act(() => applyPatchSelection(this.path, { ...selection, encoding }), {
      kind: "patch",
    });
  }
}

const statuses = new Map<string, RepoStatus>();

export function getRepoStatus(path: string): RepoStatus {
  return getOrCreate(statuses, path, () => new RepoStatus(path));
}

/** Loads the status the first time a tab is shown. */
export function ensureStatus(path: string): void {
  const status = getRepoStatus(path);
  if (!status.status && !status.loading && !status.error) void status.refresh();
}

/** Reacts to a file watcher notification. */
export function handleRepoChanged(event: RepoChangedEvent): void {
  const status = statuses.get(event.path);
  if (!status) return;
  status.scheduleRefresh();
  if (event.kind === "refs" || event.kind === "head") status.scheduleGraphReload();
}

/** Refreshes the status of one repository right away (tab focus). */
export function refreshStatus(path: string): void {
  const status = statuses.get(path);
  if (status) void status.refresh();
}

/** Drops state of repositories that are no longer open. */
export function pruneStatuses(openPaths: string[]): void {
  for (const path of [...statuses.keys()]) {
    if (!openPaths.includes(path)) {
      statuses.get(path)?.dispose();
      statuses.delete(path);
    }
  }
}

/** Test helper. */
export function resetStatuses(): void {
  for (const s of statuses.values()) s.dispose();
  statuses.clear();
}
