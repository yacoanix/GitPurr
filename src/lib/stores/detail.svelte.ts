import {
  getCommitDetail,
  getCompareDetail,
  getCompareFileDiff,
  getFileDiff,
  type CommitDetail,
  type CompareDetail,
  type FileChange,
  type FileDiff,
} from "$lib/api/diff";
import { errorMessage } from "$lib/api/repo";
import { prefs } from "$lib/stores/prefs.svelte";

export const DEBOUNCE_MS = 80;
export const DETAIL_CACHE_SIZE = 50;
export const DIFF_CACHE_SIZE = 30;

/** Insertion ordered LRU: reads refresh the key, inserts evict the oldest. */
class Lru<V> {
  private map = new Map<string, V>();
  constructor(private readonly size: number) {}

  get(key: string): V | undefined {
    const value = this.map.get(key);
    if (value !== undefined) {
      this.map.delete(key);
      this.map.set(key, value);
    }
    return value;
  }

  set(key: string, value: V): void {
    this.map.delete(key);
    this.map.set(key, value);
    while (this.map.size > this.size) {
      const oldest = this.map.keys().next().value;
      if (oldest === undefined) break;
      this.map.delete(oldest);
    }
  }

  get count(): number {
    return this.map.size;
  }
}

/** Commit detail and file diff state of one repository tab. */
export class RepoDetail {
  readonly path: string;
  /** Detail of the requested commit, `null` while loading or when nothing is selected. */
  detail = $state.raw<CommitDetail | null>(null);
  loading = $state(false);
  error = $state<string | null>(null);

  selectedFile = $state<string | null>(null);
  diff = $state.raw<FileDiff | null>(null);
  diffLoading = $state(false);
  diffError = $state<string | null>(null);
  /** The diff view is shown on top of the graph. */
  diffOpen = $state(false);

  /** Comparison between two commits; replaces the single commit file list while set. */
  compare = $state.raw<CompareDetail | null>(null);
  compareLoading = $state(false);
  compareError = $state<string | null>(null);

  private details = new Lru<CommitDetail>(DETAIL_CACHE_SIZE);
  private diffs = new Lru<FileDiff>(DIFF_CACHE_SIZE);
  private sha: string | null = null;
  compareFrom = $state<string | null>(null);
  compareTo = $state<string | null>(null);
  private compareGeneration = 0;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private generation = 0;
  private diffGeneration = 0;

  constructor(path: string) {
    this.path = path;
  }

  get cachedDetails(): number {
    return this.details.count;
  }

  get files(): FileChange[] {
    return this.compare?.files ?? this.detail?.files ?? [];
  }

  /** The comparison (loading or loaded) is active. */
  get comparing(): boolean {
    return this.compareFrom !== null;
  }

  get selectedFileChange(): FileChange | null {
    return this.files.find((f) => f.path === this.selectedFile) ?? null;
  }

  /** Index of the selected file in the file list, or -1. */
  get fileIndex(): number {
    return this.files.findIndex((f) => f.path === this.selectedFile);
  }

  /** Shows the detail of `sha` (cached ones immediately, others after a short debounce). */
  request(sha: string | null): void {
    if (sha === this.sha) return;
    this.sha = sha;
    this.exitCompare();
    clearTimeout(this.timer);
    const generation = ++this.generation;
    this.diffGeneration++;
    this.selectedFile = null;
    this.diff = null;
    this.diffLoading = false;
    this.diffError = null;
    this.diffOpen = false;
    this.error = null;
    if (sha === null) {
      this.detail = null;
      this.loading = false;
      return;
    }
    const cached = this.details.get(sha);
    if (cached) {
      this.detail = cached;
      this.loading = false;
      return;
    }
    this.detail = null;
    this.loading = true;
    this.timer = setTimeout(() => void this.fetch(sha, generation), DEBOUNCE_MS);
  }

  private async fetch(sha: string, generation: number): Promise<void> {
    try {
      const detail = await getCommitDetail(this.path, sha);
      this.details.set(sha, detail);
      if (generation !== this.generation) return;
      this.detail = detail;
    } catch (e) {
      if (generation === this.generation) this.error = errorMessage(e);
    } finally {
      if (generation === this.generation) this.loading = false;
    }
  }

  /** Selects a file of the current commit and loads its diff. */
  async selectFile(path: string, open = true): Promise<void> {
    const sha = this.sha;
    if (!sha) return;
    const ws = prefs.diffIgnoreWhitespace;
    const from = this.compareFrom;
    const to = this.compareTo;
    this.selectedFile = path;
    if (open) this.diffOpen = true;
    const key = `${from ?? ""}\0${to ?? sha}\0${path}\0${ws}`;
    const generation = ++this.diffGeneration;
    this.diffError = null;
    const cached = this.diffs.get(key);
    if (cached) {
      this.diff = cached;
      this.diffLoading = false;
      return;
    }
    this.diff = null;
    this.diffLoading = true;
    try {
      const diff =
        from !== null && to !== null
          ? await getCompareFileDiff(this.path, from, to, path, ws)
          : await getFileDiff(this.path, sha, path, ws);
      this.diffs.set(key, diff);
      if (generation !== this.diffGeneration) return;
      this.diff = diff;
    } catch (e) {
      if (generation === this.diffGeneration) this.diffError = errorMessage(e);
    } finally {
      if (generation === this.diffGeneration) this.diffLoading = false;
    }
  }

  /** Moves to the previous (-1) or next (1) file of the commit. */
  async stepFile(direction: -1 | 1): Promise<void> {
    const files = this.files;
    if (files.length === 0) return;
    const current = this.fileIndex;
    const next = current < 0 ? 0 : current + direction;
    if (next < 0 || next >= files.length) return;
    await this.selectFile(files[next].path);
  }

  /** Reloads the diff of the selected file (the whitespace option changed). */
  async reloadDiff(): Promise<void> {
    if (this.selectedFile) await this.selectFile(this.selectedFile, false);
  }

  closeDiff(): void {
    this.diffOpen = false;
  }

  /** Shows the changes between `from` (base) and `to`, keeping the current selection. */
  async startCompare(from: string, to: string): Promise<void> {
    if (from === to) return;
    if (this.sha !== from) this.request(from);
    const generation = ++this.compareGeneration;
    this.resetFileSelection();
    this.compareFrom = from;
    this.compareTo = to;
    this.compare = null;
    this.compareError = null;
    this.compareLoading = true;
    try {
      const compare = await getCompareDetail(this.path, from, to);
      if (generation === this.compareGeneration) this.compare = compare;
    } catch (e) {
      if (generation === this.compareGeneration) this.compareError = errorMessage(e);
    } finally {
      if (generation === this.compareGeneration) this.compareLoading = false;
    }
  }

  /** Leaves compare mode, back to the single commit view. */
  exitCompare(): void {
    if (this.compareFrom === null) return;
    this.compareGeneration++;
    this.compareFrom = null;
    this.compareTo = null;
    this.compare = null;
    this.compareError = null;
    this.compareLoading = false;
    this.resetFileSelection();
  }

  private resetFileSelection(): void {
    this.diffGeneration++;
    this.selectedFile = null;
    this.diff = null;
    this.diffLoading = false;
    this.diffError = null;
    this.diffOpen = false;
  }
}

// eslint-disable-next-line svelte/prefer-svelte-reactivity
const details = new Map<string, RepoDetail>();

export function getDetail(path: string): RepoDetail {
  let detail = details.get(path);
  if (!detail) {
    detail = new RepoDetail(path);
    details.set(path, detail);
  }
  return detail;
}

/** Drops state of repositories that are no longer open. */
export function pruneDetails(openPaths: string[]): void {
  for (const path of [...details.keys()]) {
    if (!openPaths.includes(path)) details.delete(path);
  }
}

/** Test helper. */
export function resetDetails(): void {
  details.clear();
}
