import type { GraphFilter } from "#lib/api/graph.ts";
import type { RefsInfo } from "#lib/api/repo.ts";
import { getGraph } from "#lib/stores/graph.svelte.ts";
import { getFilter, setFilter } from "#lib/stores/graphfilter.svelte.ts";
import {
  DEFAULT_FILTER,
  FILTER_DEBOUNCE_MS,
  localKey,
  remoteKey,
  setScope,
  soloRef,
  toggleRef,
} from "#lib/stores/graphfilter.ts";
import type { RefScope } from "#lib/api/graph.ts";

const timers = new Map<string, ReturnType<typeof setTimeout>>();

/** Every local and remote branch as filter keys. */
export function branchKeys(refs: RefsInfo | null): string[] {
  return [
    ...(refs?.local ?? []).map((b) => localKey(b.name)),
    ...(refs?.remotes ?? []).map((b) => remoteKey(b.fullName)),
  ];
}

/** Stores `next` and recomputes the graph (after a short delay while the user types). */
export function applyFilter(path: string, next: GraphFilter, debounce = false): void {
  setFilter(path, next);
  clearTimeout(timers.get(path));
  const run = () => {
    timers.delete(path);
    const graph = getGraph(path);
    graph.scrollTop = 0;
    void graph.load().then(() => graph.scrollToTop());
  };
  if (debounce) timers.set(path, setTimeout(run, FILTER_DEBOUNCE_MS));
  else run();
}

export function resetFilter(path: string): void {
  applyFilter(path, { ...DEFAULT_FILTER, hidden: [] });
}

export function changeScope(path: string, scope: RefScope): void {
  applyFilter(path, setScope(getFilter(path), scope));
}

export function toggleHideRemotes(path: string): void {
  const f = getFilter(path);
  applyFilter(path, { ...f, hideRemotes: !f.hideRemotes });
}

export function changeText(path: string, field: "author" | "path", value: string): void {
  applyFilter(path, { ...getFilter(path), [field]: value }, true);
}

export function toggleBranch(
  path: string,
  key: string,
  refs: RefsInfo | null,
  currentKey: string | null,
): void {
  applyFilter(path, toggleRef(getFilter(path), key, branchKeys(refs), currentKey));
}

export function showOnly(path: string, key: string, refs: RefsInfo | null): void {
  applyFilter(path, soloRef(getFilter(path), key, branchKeys(refs)));
}
