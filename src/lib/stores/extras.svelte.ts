import { listSubmodules, type SubmoduleInfo } from "#lib/api/submodule.ts";
import { listWorktrees, type WorktreeInfo } from "#lib/api/worktree.ts";
import { getOrCreate } from "#lib/stores/registry.svelte.ts";

/** Wait after the last event before re-reading submodules and worktrees. */
export const EXTRAS_DEBOUNCE_MS = 300;

/** Submodules and worktrees of one repository (sidebar sections). */
export class RepoExtras {
  readonly path: string;
  submodules = $state.raw<SubmoduleInfo[]>([]);
  worktrees = $state.raw<WorktreeInfo[]>([]);
  private generation = 0;
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(path: string) {
    this.path = path;
  }

  /** Re-reads both lists; a failing list is shown as empty. */
  async refresh(): Promise<void> {
    clearTimeout(this.timer);
    const generation = ++this.generation;
    const [submodules, worktrees] = await Promise.all([
      listSubmodules(this.path).catch(() => [] as SubmoduleInfo[]),
      listWorktrees(this.path).catch(() => [] as WorktreeInfo[]),
    ]);
    if (generation !== this.generation) return;
    this.submodules = submodules;
    this.worktrees = worktrees;
  }

  scheduleRefresh(delay = EXTRAS_DEBOUNCE_MS): void {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.refresh(), delay);
  }

  dispose(): void {
    clearTimeout(this.timer);
  }
}

// eslint-disable-next-line svelte/prefer-svelte-reactivity
const extras = new Map<string, RepoExtras>();

export function getExtras(path: string): RepoExtras {
  return getOrCreate(extras, path, () => new RepoExtras(path));
}

/** Drops state of repositories that are no longer open. */
export function pruneExtras(openPaths: string[]): void {
  for (const path of [...extras.keys()]) {
    if (!openPaths.includes(path)) {
      extras.get(path)?.dispose();
      extras.delete(path);
    }
  }
}

/** Test helper. */
export function resetExtras(): void {
  for (const e of extras.values()) e.dispose();
  extras.clear();
}
