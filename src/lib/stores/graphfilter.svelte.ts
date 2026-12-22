import type { GraphFilter } from "#lib/api/graph.ts";
import { DEFAULT_FILTER, FILTERS_KEY, isFilterActive, parseFilters } from "./graphfilter";

function read(): string | null {
  try {
    return globalThis.localStorage?.getItem(FILTERS_KEY) ?? null;
  } catch {
    return null;
  }
}

/** Graph filter per repository path, persisted in localStorage. */
const filters = $state<Record<string, GraphFilter>>(parseFilters(read()));

function persist(): void {
  try {
    globalThis.localStorage?.setItem(FILTERS_KEY, JSON.stringify(filters));
  } catch {
    // Persistence is best-effort.
  }
}

export function getFilter(path: string): GraphFilter {
  return filters[path] ?? DEFAULT_FILTER;
}

/** Stores the filter of a repository (an inactive filter is forgotten). */
export function setFilter(path: string, filter: GraphFilter): void {
  if (isFilterActive(filter)) filters[path] = filter;
  else delete filters[path];
  persist();
}

/** Test helper. */
export function resetFilters(): void {
  for (const key of Object.keys(filters)) delete filters[key];
}
