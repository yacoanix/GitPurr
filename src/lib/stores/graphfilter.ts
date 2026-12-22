import type { GraphFilter, RefScope } from "#lib/api/graph.ts";

export const DEFAULT_FILTER: GraphFilter = {
  scope: "all",
  hidden: [],
  hideRemotes: false,
  author: "",
  path: "",
};

export const FILTERS_KEY = "gitpurr.graphFilters";
export const FILTER_DEBOUNCE_MS = 300;

const SCOPES: readonly RefScope[] = ["all", "current", "selected"];

export const localKey = (name: string): string => `refs/heads/${name}`;
/** `fullName` is `origin/main`. */
export const remoteKey = (fullName: string): string => `refs/remotes/${fullName}`;
export const isRemoteKey = (key: string): boolean => key.startsWith("refs/remotes/");

/** True when anything narrows the graph. */
export function isFilterActive(f: GraphFilter): boolean {
  return (
    f.scope !== "all" ||
    f.hidden.length > 0 ||
    f.hideRemotes ||
    f.author.trim() !== "" ||
    f.path.trim() !== ""
  );
}

/** Which kinds of restriction are active, for the indicator. */
export type FilterPart = "scope" | "remotes" | "author" | "path";

export function activeParts(f: GraphFilter): FilterPart[] {
  const parts: FilterPart[] = [];
  if (f.scope === "current" || (f.scope === "selected" && f.hidden.length > 0)) {
    parts.push("scope");
  }
  if (f.hideRemotes) parts.push("remotes");
  if (f.author.trim() !== "") parts.push("author");
  if (f.path.trim() !== "") parts.push("path");
  return parts;
}

/** Whether the branch `key` is shown (the checked-out branch is `currentKey`). */
export function isRefVisible(f: GraphFilter, key: string, currentKey: string | null): boolean {
  if (isRemoteKey(key) && f.hideRemotes) return false;
  if (f.scope === "current") return key === currentKey;
  if (f.scope === "selected") return !f.hidden.includes(key);
  return true;
}

/** Eye toggle of one branch; `allKeys` lists every local and remote branch. */
export function toggleRef(
  f: GraphFilter,
  key: string,
  allKeys: readonly string[],
  currentKey: string | null,
): GraphFilter {
  // Remote branches cannot be shown one by one while all remotes are hidden.
  if (isRemoteKey(key) && f.hideRemotes) return f;
  const visible = new Set(allKeys.filter((k) => isRefVisible(f, k, currentKey)));
  if (visible.has(key)) visible.delete(key);
  else visible.add(key);
  const hidden = allKeys.filter((k) => !visible.has(k));
  return { ...f, scope: hidden.length === 0 ? "all" : "selected", hidden };
}

/** Shows only `key`. */
export function soloRef(f: GraphFilter, key: string, allKeys: readonly string[]): GraphFilter {
  const hidden = allKeys.filter((k) => k !== key);
  return { ...f, scope: hidden.length === 0 ? "all" : "selected", hidden, hideRemotes: false };
}

/** True when `key` is the only visible branch. */
export function isSolo(f: GraphFilter, key: string, allKeys: readonly string[]): boolean {
  return (
    f.scope === "selected" &&
    !f.hideRemotes &&
    allKeys.length > 1 &&
    allKeys.every((k) => (k === key ? !f.hidden.includes(k) : f.hidden.includes(k)))
  );
}

export function setScope(f: GraphFilter, scope: RefScope): GraphFilter {
  return { ...f, scope, hidden: scope === "selected" ? f.hidden : [] };
}

/** Clean copy sent to the backend. */
export function toBackend(f: GraphFilter): GraphFilter {
  return { ...f, hidden: [...f.hidden], author: f.author.trim(), path: f.path.trim() };
}

/** Validates one stored filter, ignoring anything invalid. */
export function parseFilter(raw: unknown): GraphFilter {
  const f = { ...DEFAULT_FILTER, hidden: [] as string[] };
  if (!raw || typeof raw !== "object") return f;
  const s = raw as Record<string, unknown>;
  if (SCOPES.includes(s.scope as RefScope)) f.scope = s.scope as RefScope;
  if (Array.isArray(s.hidden))
    f.hidden = s.hidden.filter((h): h is string => typeof h === "string");
  if (typeof s.hideRemotes === "boolean") f.hideRemotes = s.hideRemotes;
  if (typeof s.author === "string") f.author = s.author;
  if (typeof s.path === "string") f.path = s.path;
  return f;
}

/** Parses the per-repository map stored in localStorage; inactive entries are dropped. */
export function parseFilters(raw: string | null | undefined): Record<string, GraphFilter> {
  const out: Record<string, GraphFilter> = {};
  try {
    const saved: unknown = JSON.parse(raw ?? "null");
    if (saved && typeof saved === "object") {
      for (const [path, value] of Object.entries(saved)) {
        const f = parseFilter(value);
        if (isFilterActive(f)) out[path] = f;
      }
    }
  } catch {
    // Corrupt storage: start without filters.
  }
  return out;
}
