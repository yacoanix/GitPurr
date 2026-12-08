import { searchCommits } from "$lib/api/diff";
import { errorMessage } from "$lib/api/repo";
import { getGraph } from "$lib/stores/graph.svelte";

export const SEARCH_DEBOUNCE_MS = 200;
export const SEARCH_LIMIT = 500;

/** Commit search state of one repository tab. */
export class RepoSearch {
  readonly path: string;
  open = $state(false);
  query = $state("");
  results = $state.raw<number[]>([]);
  /** Position in `results` of the focused match, -1 when none. */
  current = $state(-1);
  error = $state<string | null>(null);
  /** Row indices of all matches, for highlighting. */
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  matches = $state.raw<ReadonlySet<number>>(new Set());

  private timer: ReturnType<typeof setTimeout> | undefined;
  private generation = 0;

  constructor(path: string) {
    this.path = path;
  }

  /** True when the backend stopped at the result limit. */
  get capped(): boolean {
    return this.results.length >= SEARCH_LIMIT;
  }

  show(): void {
    this.open = true;
  }

  close(): void {
    clearTimeout(this.timer);
    this.generation++;
    this.open = false;
    this.query = "";
    this.apply([], -1);
    this.error = null;
  }

  /** Updates the query and runs the search after a short debounce. */
  setQuery(query: string): void {
    this.query = query;
    clearTimeout(this.timer);
    const generation = ++this.generation;
    if (query.trim() === "") {
      this.apply([], -1);
      this.error = null;
      return;
    }
    this.timer = setTimeout(() => void this.run(generation), SEARCH_DEBOUNCE_MS);
  }

  /** Re-runs the current query immediately (e.g. after the graph reloaded). */
  refresh(): void {
    if (this.query.trim() === "") return;
    clearTimeout(this.timer);
    void this.run(++this.generation);
  }

  private async run(generation: number): Promise<void> {
    try {
      const results = await searchCommits(this.path, this.query.trim(), SEARCH_LIMIT);
      if (generation !== this.generation) return;
      this.error = null;
      const selected = getGraph(this.path).selectedIndex ?? 0;
      const first = results.findIndex((i) => i >= selected);
      this.apply(results, results.length === 0 ? -1 : first < 0 ? 0 : first);
      if (this.current >= 0) await this.jump();
    } catch (e) {
      if (generation === this.generation) {
        this.error = errorMessage(e);
        this.apply([], -1);
      }
    }
  }

  private apply(results: number[], current: number): void {
    this.results = results;
    this.current = current;
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    this.matches = new Set(results);
  }

  private async jump(): Promise<void> {
    const index = this.results[this.current];
    if (index === undefined) return;
    await getGraph(this.path).selectIndex(index, "center");
  }

  /** Focuses the next (1) or previous (-1) match, wrapping around. */
  async step(direction: 1 | -1): Promise<void> {
    const n = this.results.length;
    if (n === 0) return;
    this.current = (this.current + direction + n) % n;
    await this.jump();
  }
}

// eslint-disable-next-line svelte/prefer-svelte-reactivity
const searches = new Map<string, RepoSearch>();

export function getSearch(path: string): RepoSearch {
  let search = searches.get(path);
  if (!search) {
    search = new RepoSearch(path);
    searches.set(path, search);
  }
  return search;
}

/** Drops state of repositories that are no longer open. */
export function pruneSearches(openPaths: string[]): void {
  for (const path of [...searches.keys()]) {
    if (!openPaths.includes(path)) searches.delete(path);
  }
}
