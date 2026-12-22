import {
  findCommitRow,
  getGraphRows,
  loadGraph,
  loadGraphPreview,
  type CommitRow,
  type GraphMeta,
} from "#lib/api/graph.ts";
import { errorMessage } from "#lib/api/repo.ts";
import { t } from "#lib/i18n/index.ts";
import { beginBusy } from "#lib/stores/busy.svelte.ts";
import { refreshRefs } from "#lib/stores/repos.svelte.ts";
import { getFilter } from "#lib/stores/graphfilter.svelte.ts";
import { toBackend } from "#lib/stores/graphfilter.ts";
import { getOrCreate } from "#lib/stores/registry.svelte.ts";

export const PAGE_SIZE = 200;
export const MAX_PAGES = 20;
/** Page requests allowed in flight at once while scrolling. */
export const MAX_INFLIGHT = 3;

export interface RevealRequest {
  index: number;
  /** Center the row in the viewport instead of scrolling the minimum amount. */
  center: boolean;
  nonce: number;
}

/**
 * Graph state of one repository. Rows live in a plain (non reactive) LRU page
 * cache; `version` is bumped whenever pages change so views can re-render.
 */
export class RepoGraph {
  readonly path: string;
  meta = $state.raw<GraphMeta | null>(null);
  loading = $state(false);
  error = $state<string | null>(null);
  version = $state(0);
  selectedSha = $state<string | null>(null);
  selectedIndex = $state<number | null>(null);
  selectedCommit = $state.raw<CommitRow | null>(null);
  reveal = $state.raw<RevealRequest | null>(null);
  /** The synthetic WIP row (working tree changes) is selected instead of a commit. */
  wipSelected = $state(false);
  /** Row index of the HEAD commit, `null` when unknown or unborn. */
  headIndex = $state<number | null>(null);
  /** Only the first page of a big repository is known; the full history is still loading. */
  partial = $state(false);
  /** Last scroll offset, restored when the tab is shown again. */
  scrollTop = 0;

  // Plain maps on purpose: reads must not be tracked; `version` signals changes.
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  private pages = new Map<number, CommitRow[]>();
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  private inflight = new Map<number, Promise<void>>();
  /** Pages wanted by the view but not requested yet (newest last). */
  private queue: number[] = [];
  private generation = 0;
  private revealNonce = 0;
  /** Page most recently moved to the end of `pages` (cheap LRU check). */
  private lastUsed = -1;

  constructor(path: string) {
    this.path = path;
  }

  get total(): number {
    return this.meta?.total ?? 0;
  }

  /** Number of cached pages (for tests and diagnostics). */
  get cachedPages(): number[] {
    return [...this.pages.keys()];
  }

  /** Row `index` if its page is cached; otherwise starts fetching it. */
  rowAt(index: number): CommitRow | undefined {
    void this.version;
    if (!this.meta || index < 0 || index >= this.meta.total) return undefined;
    const page = Math.floor(index / PAGE_SIZE);
    const rows = this.pages.get(page);
    if (rows) {
      this.touch(page, rows);
      return rows[index - page * PAGE_SIZE];
    }
    this.enqueue(page);
    return undefined;
  }

  /**
   * Tells the store which commit rows are on screen. Queued page requests the user has
   * already scrolled past are dropped, so dragging the scrollbar does not fetch every page
   * on the way.
   */
  setVisible(first: number, last: number): void {
    const lo = Math.floor(first / PAGE_SIZE);
    const hi = Math.floor(last / PAGE_SIZE);
    this.queue = this.queue.filter((p) => p >= lo && p <= hi);
  }

  /** Pages waiting for a request slot (for tests and diagnostics). */
  get queuedPages(): number[] {
    return [...this.queue];
  }

  private enqueue(page: number): void {
    if (this.inflight.has(page) || this.queue.includes(page)) return;
    this.queue.push(page);
    this.pump();
  }

  /** Starts queued requests (newest first) while request slots are free. */
  private pump(): void {
    while (this.inflight.size < MAX_INFLIGHT && this.queue.length > 0) {
      const page = this.queue.pop();
      if (page === undefined) break;
      void this.fetchPage(page).then(() => this.pump());
    }
  }

  private touch(page: number, rows: CommitRow[]): void {
    // Map keeps insertion order: the last key is the most recently used. Rendering asks
    // for ~50 rows per frame, almost all on the same page, so skip the reinsert.
    if (this.lastUsed === page) return;
    this.pages.delete(page);
    this.pages.set(page, rows);
    this.lastUsed = page;
  }

  /** Fetches a page once, deduplicating concurrent requests. */
  fetchPage(page: number): Promise<void> {
    if (this.pages.has(page)) return Promise.resolve();
    const existing = this.inflight.get(page);
    if (existing) return existing;
    const generation = this.generation;
    const promise = getGraphRows(this.path, page * PAGE_SIZE, PAGE_SIZE)
      .then((rows) => {
        if (generation !== this.generation) return;
        this.pages.set(page, rows);
        this.lastUsed = page;
        while (this.pages.size > MAX_PAGES) {
          const oldest = this.pages.keys().next().value;
          if (oldest === undefined) break;
          this.pages.delete(oldest);
        }
        this.version++;
      })
      .catch((e: unknown) => {
        if (generation === this.generation) this.error = errorMessage(e);
      })
      .finally(() => {
        if (this.inflight.get(page) === promise) this.inflight.delete(page);
      });
    this.inflight.set(page, promise);
    return promise;
  }

  private running: Promise<void> | null = null;
  private dirty = false;

  /**
   * (Re)computes the graph in the backend and swaps in the first page. Single-flight: a call
   * made while a load runs does not start another full rebuild, it asks for exactly one more
   * run after the current one and resolves when that trailing run is done.
   */
  load(): Promise<void> {
    if (this.running) {
      this.dirty = true;
      return this.running;
    }
    const run = (async () => {
      try {
        do {
          this.dirty = false;
          await this.loadOnce();
        } while (this.dirty);
      } finally {
        this.running = null;
      }
    })();
    this.running = run;
    return run;
  }

  private async loadOnce(): Promise<void> {
    const generation = ++this.generation;
    this.inflight.clear();
    this.queue = [];
    this.loading = true;
    this.error = null;
    // Reloads after a change are quiet; only the first load of a repository is announced.
    const endBusy = this.meta ? null : beginBusy(t("busy.loadRepo"), { repo: this.path });
    try {
      const filter = toBackend(getFilter(this.path));
      let fullDone = false;
      if (!this.meta) {
        // First load of a big repository: show the first page as soon as the commit-graph
        // delivers it, while the full walk below keeps running.
        void loadGraphPreview(this.path, PAGE_SIZE, filter)
          .then((preview) => {
            if (!preview || fullDone || generation !== this.generation) return;
            this.pages.set(0, preview.rows);
            this.lastUsed = 0;
            this.meta = {
              total: preview.rows.length,
              maxColumns: preview.maxColumns,
              headSha: preview.headSha,
            };
            this.partial = true;
            this.version++;
          })
          .catch(() => {});
      }
      const meta = await loadGraph(this.path, filter);
      fullDone = true;
      const first = meta.total > 0 ? await getGraphRows(this.path, 0, PAGE_SIZE) : [];
      if (generation !== this.generation) return;
      this.pages.clear();
      this.lastUsed = -1;
      if (first.length > 0) {
        this.pages.set(0, first);
        this.lastUsed = 0;
      }
      this.meta = meta;
      this.version++;
      await this.restoreSelection(generation);
    } catch (e) {
      if (generation === this.generation) this.error = errorMessage(e);
    } finally {
      if (generation === this.generation) {
        this.loading = false;
        this.partial = false;
      }
      endBusy?.();
    }
  }

  private async restoreSelection(generation: number): Promise<void> {
    if (!this.selectedSha) return;
    const index = await findCommitRow(this.path, this.selectedSha);
    if (generation !== this.generation) return;
    if (index === null) {
      this.clearSelection();
      return;
    }
    await this.selectIndex(index);
  }

  /** Selects the WIP row (commit index -1); the commit selection is cleared. */
  selectWip(reveal = false): void {
    this.clearSelection();
    this.wipSelected = true;
    if (reveal) this.reveal = { index: -1, center: false, nonce: ++this.revealNonce };
  }

  /** Looks up the row of the HEAD commit (anchor of the WIP node). */
  async refreshHead(): Promise<void> {
    const sha = this.meta?.headSha ?? null;
    if (!sha) {
      this.headIndex = null;
      return;
    }
    const index = await findCommitRow(this.path, sha);
    if (this.meta?.headSha === sha) this.headIndex = index ?? null;
  }

  /** Scrolls the view back to the first row (e.g. after the filter changed). */
  scrollToTop(): void {
    this.reveal = { index: 0, center: false, nonce: ++this.revealNonce };
  }

  clearSelection(): void {
    this.selectedSha = null;
    this.selectedIndex = null;
    this.selectedCommit = null;
  }

  /** Selects row `index` (clamped), fetching its page if needed. */
  async selectIndex(index: number, reveal: "none" | "nearest" | "center" = "none"): Promise<void> {
    if (this.total === 0) return;
    const clamped = Math.min(Math.max(0, index), this.total - 1);
    await this.fetchPage(Math.floor(clamped / PAGE_SIZE));
    const row = this.rowAt(clamped);
    if (!row) return;
    this.wipSelected = false;
    this.selectedIndex = clamped;
    this.selectedSha = row.sha;
    this.selectedCommit = row;
    if (reveal !== "none") {
      this.reveal = { index: clamped, center: reveal === "center", nonce: ++this.revealNonce };
    }
  }

  /** Selects the commit with the given sha (centered by default). Returns false if absent. */
  async selectSha(sha: string, reveal: "none" | "nearest" | "center" = "center"): Promise<boolean> {
    const index = await findCommitRow(this.path, sha);
    if (index === null) return false;
    await this.selectIndex(index, reveal);
    return true;
  }
}

// eslint-disable-next-line svelte/prefer-svelte-reactivity
const graphs = new Map<string, RepoGraph>();

export function getGraph(path: string): RepoGraph {
  return getOrCreate(graphs, path, () => new RepoGraph(path));
}

/** Loads the graph the first time a tab is shown. */
export function ensureGraph(path: string): void {
  const graph = getGraph(path);
  if (!graph.meta && !graph.loading && !graph.error) void graph.load();
}

/** Recomputes the graph and the sidebar refs. */
export async function loadGraphFor(path: string): Promise<void> {
  await Promise.all([getGraph(path).load(), refreshRefs(path)]);
}

// Repositories whose watcher-driven reloads are suspended because an operation is running
// (its own refresh runs when it ends).
// eslint-disable-next-line svelte/prefer-svelte-reactivity
const heldReloads = new Map<string, number>();

export function holdGraphReloads(path: string): void {
  heldReloads.set(path, (heldReloads.get(path) ?? 0) + 1);
}

export function releaseGraphReloads(path: string): void {
  const left = (heldReloads.get(path) ?? 0) - 1;
  if (left > 0) heldReloads.set(path, left);
  else heldReloads.delete(path);
}

export function graphReloadsHeld(path: string): boolean {
  return heldReloads.has(path);
}

/** Drops state of repositories that are no longer open. */
export function pruneGraphs(openPaths: string[]): void {
  for (const path of [...graphs.keys()]) {
    if (!openPaths.includes(path)) graphs.delete(path);
  }
}

/** Test helper. */
export function resetGraphs(): void {
  graphs.clear();
}
