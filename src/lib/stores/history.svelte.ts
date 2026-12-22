import type { FileChange, FileDiff } from "#lib/api/diff.ts";
import { getFileDiff } from "#lib/api/diff.ts";
import {
  getBlame,
  getFileHistory,
  listRepoFiles,
  type BlameResult,
  type HistoryCursor,
  type HistoryEntry,
} from "#lib/api/history.ts";
import { errorMessage } from "#lib/api/repo.ts";
import type { DiffSource } from "#lib/components/diff/source.ts";
import { neighborIndex } from "#lib/components/diff/tree.ts";
import { encodingFor } from "#lib/stores/encoding.svelte.ts";
import { encodingKey } from "#lib/stores/encoding.ts";
import { diffContextLines, prefs } from "#lib/stores/prefs.svelte.ts";
import { getOrCreate } from "#lib/stores/registry.svelte.ts";

export const HISTORY_PAGE_SIZE = 50;

/** `pick` is the file picker that leads to the history of the chosen file. */
export type HistoryMode = "pick" | "history" | "blame";

/** Counts the added and deleted lines of a diff. */
export function diffCounts(diff: FileDiff): { additions: number; deletions: number } {
  let additions = 0;
  let deletions = 0;
  for (const hunk of diff.hunks) {
    for (const line of hunk.lines) {
      if (line.kind === "add") additions++;
      else if (line.kind === "del") deletions++;
    }
  }
  return { additions, deletions };
}

/**
 * File history and blame views of one repository tab. Also acts as the diff source of
 * the history view, showing the diff of the selected entry for the tracked file.
 */
export class RepoHistory implements DiffSource {
  readonly path: string;
  /** Which overlay is open; `null` when none. */
  mode = $state<HistoryMode | null>(null);
  filePath = $state("");
  /** Commit the walk (or the blame) starts from; `null` is HEAD. */
  startSha = $state<string | null>(null);

  entries = $state.raw<HistoryEntry[]>([]);
  hasMore = $state(false);
  listLoading = $state(false);
  listError = $state<string | null>(null);
  selectedSha = $state<string | null>(null);

  diff = $state.raw<FileDiff | null>(null);
  loading = $state(false);
  error = $state<string | null>(null);

  blame = $state.raw<BlameResult | null>(null);
  blameLoading = $state(false);
  blameError = $state<string | null>(null);

  /** Files tracked at HEAD, offered by the picker. */
  files = $state.raw<string[]>([]);
  filesLoading = $state(false);
  filesError = $state<string | null>(null);
  /** The picker was opened over a file history: cancelling goes back to it. */
  private returnToHistory = false;
  private filesGeneration = 0;

  private cursor: HistoryCursor | null = null;
  private generation = 0;
  private diffGeneration = 0;
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  private diffs = new Map<string, FileDiff>();

  constructor(path: string) {
    this.path = path;
  }

  get selectedEntry(): HistoryEntry | null {
    return this.entries.find((e) => e.sha === this.selectedSha) ?? null;
  }

  /** `DiffSource`: a synthetic file change describing the selected entry. */
  get change(): FileChange | null {
    const entry = this.selectedEntry;
    const diff = this.diff;
    if (!entry || !diff) return null;
    const { additions, deletions } = diffCounts(diff);
    return {
      path: diff.path,
      oldPath: diff.oldPath,
      status: entry.status,
      additions,
      deletions,
      isBinary: diff.isBinary,
    };
  }

  get diffPath(): string | null {
    return this.selectedEntry?.path ?? null;
  }

  get key(): string {
    return `${this.selectedSha ?? ""}\0${this.selectedEntry?.path ?? ""}`;
  }

  /** Opens the file picker and (re)loads the tracked files. */
  async openPicker(): Promise<void> {
    this.returnToHistory = this.mode === "history" && this.filePath !== "";
    this.mode = "pick";
    const generation = ++this.filesGeneration;
    this.filesLoading = true;
    this.filesError = null;
    try {
      const files = await listRepoFiles(this.path);
      if (generation === this.filesGeneration) this.files = files;
    } catch (e) {
      if (generation === this.filesGeneration) this.filesError = errorMessage(e);
    } finally {
      if (generation === this.filesGeneration) this.filesLoading = false;
    }
  }

  /** Leaves the picker: back to the open file history, or to the graph. */
  cancelPicker(): void {
    if (this.mode !== "pick") return;
    this.filesGeneration++;
    this.filesLoading = false;
    if (this.returnToHistory) this.mode = "history";
    else this.close();
  }

  /** Opens the history of `filePath` as of commit `sha` (HEAD when `null`). */
  async openHistory(filePath: string, sha: string | null): Promise<void> {
    const generation = ++this.generation;
    this.diffGeneration++;
    this.mode = "history";
    this.filePath = filePath;
    this.startSha = sha;
    this.entries = [];
    this.hasMore = false;
    this.cursor = null;
    this.selectedSha = null;
    this.diff = null;
    this.error = null;
    this.loading = false;
    this.listError = null;
    this.diffs.clear();
    await this.fetchPage(generation, true);
  }

  /** Loads the next page of the open history. */
  async loadMore(): Promise<void> {
    if (this.mode !== "history" || !this.hasMore || this.listLoading) return;
    await this.fetchPage(this.generation, false);
  }

  private async fetchPage(generation: number, selectFirst: boolean): Promise<void> {
    this.listLoading = true;
    try {
      const page = await getFileHistory(
        this.path,
        this.filePath,
        this.startSha,
        this.cursor,
        HISTORY_PAGE_SIZE,
      );
      if (generation !== this.generation) return;
      this.entries = [...this.entries, ...page.entries];
      this.hasMore = page.hasMore;
      this.cursor = { scanned: page.scanned, trackedPath: page.nextPath };
      if (selectFirst && page.entries.length > 0) await this.selectEntry(page.entries[0].sha);
    } catch (e) {
      if (generation === this.generation) this.listError = errorMessage(e);
    } finally {
      if (generation === this.generation) this.listLoading = false;
    }
  }

  /** Selects the previous (-1) or next (1) commit of the list, loading more at its end. */
  async stepEntry(direction: -1 | 1): Promise<void> {
    const current = this.entries.findIndex((e) => e.sha === this.selectedSha);
    let next = neighborIndex(current, direction, this.entries.length);
    if (next < 0 && direction === 1 && this.hasMore && current >= 0) {
      const before = this.entries.length;
      await this.loadMore();
      if (this.entries.length > before) next = before;
    }
    if (next >= 0) await this.selectEntry(this.entries[next].sha);
  }

  /** Selects an entry and loads the diff of the file in that commit. */
  async selectEntry(sha: string): Promise<void> {
    const entry = this.entries.find((e) => e.sha === sha);
    if (!entry) return;
    this.selectedSha = sha;
    const ws = prefs.diffIgnoreWhitespace;
    const ctx = diffContextLines();
    const enc = encodingFor(this.path, entry.path);
    const key = `${sha}\0${entry.path}\0${ws}\0${ctx ?? ""}\0${encodingKey(enc)}`;
    const generation = ++this.diffGeneration;
    this.error = null;
    const cached = this.diffs.get(key);
    if (cached) {
      this.diff = cached;
      this.loading = false;
      return;
    }
    this.diff = null;
    this.loading = true;
    try {
      const diff = await getFileDiff(this.path, sha, entry.path, ws, ctx, enc);
      this.diffs.set(key, diff);
      if (generation !== this.diffGeneration) return;
      this.diff = diff;
    } catch (e) {
      if (generation === this.diffGeneration) this.error = errorMessage(e);
    } finally {
      if (generation === this.diffGeneration) this.loading = false;
    }
  }

  /** `DiffSource`: reloads the selected entry (the whitespace option changed). */
  reload(): void {
    if (this.selectedSha) void this.selectEntry(this.selectedSha);
  }

  /** Opens the blame of `filePath` as of commit `sha` (HEAD when `null`). */
  async openBlame(filePath: string, sha: string | null): Promise<void> {
    const generation = ++this.generation;
    this.mode = "blame";
    this.filePath = filePath;
    this.startSha = sha;
    this.blame = null;
    this.blameError = null;
    this.blameLoading = true;
    try {
      const blame = await getBlame(this.path, filePath, sha, encodingFor(this.path, filePath));
      if (generation === this.generation) this.blame = blame;
    } catch (e) {
      if (generation === this.generation) this.blameError = errorMessage(e);
    } finally {
      if (generation === this.generation) this.blameLoading = false;
    }
  }

  close(): void {
    this.generation++;
    this.diffGeneration++;
    this.filesGeneration++;
    this.filesLoading = false;
    this.returnToHistory = false;
    this.mode = null;
    this.entries = [];
    this.diff = null;
    this.blame = null;
    this.diffs.clear();
  }
}

// eslint-disable-next-line svelte/prefer-svelte-reactivity
const histories = new Map<string, RepoHistory>();

export function getHistory(path: string): RepoHistory {
  return getOrCreate(histories, path, () => new RepoHistory(path));
}

/** Drops state of repositories that are no longer open. */
export function pruneHistories(openPaths: string[]): void {
  for (const path of [...histories.keys()]) {
    if (!openPaths.includes(path)) histories.delete(path);
  }
}

/** Test helper. */
export function resetHistories(): void {
  histories.clear();
}
