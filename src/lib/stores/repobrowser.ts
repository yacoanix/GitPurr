import type {
  Account,
  LocalClone,
  Namespace,
  ProviderId,
  RepoScope,
  RepoSort,
  RepoSummary,
} from "#lib/api/integrations.ts";
import type { MessageKey } from "#lib/i18n/index.ts";
import { formatDate } from "#lib/components/graph/format.ts";
import { errorKind } from "#lib/components/common/clone.ts";

/** Pseudo account id of the entry that merges every account. */
export const ALL_ACCOUNTS = "all";

/** A repository of the browser, with the account it was listed through. */
export interface BrowsedRepo extends RepoSummary {
  accountId: string;
  provider: ProviderId;
  host: string;
}

export interface BrowseSelection {
  /** Account id, or [`ALL_ACCOUNTS`]. */
  accountId: string;
  scope: RepoScope;
}

/** One provider listing the browser reads: an account and a scope. */
export interface Source {
  accountId: string;
  scope: RepoScope;
}

export interface RepoFilters {
  hideForks: boolean;
  hideArchived: boolean;
}

export const NO_FILTERS: RepoFilters = { hideForks: false, hideArchived: false };

/** Bitbucket has no starred repositories. */
export function supportsStarred(provider: ProviderId): boolean {
  return provider !== "bitbucket";
}

export function scopeKey(scope: RepoScope): string {
  return scope.kind === "namespace" ? `ns:${scope.slug}` : scope.kind;
}

export function sameSelection(a: BrowseSelection, b: BrowseSelection): boolean {
  return a.accountId === b.accountId && scopeKey(a.scope) === scopeKey(b.scope);
}

/** The listings behind a selection: "All accounts" reads everything of every account. */
export function sourcesFor(selection: BrowseSelection, accounts: readonly Account[]): Source[] {
  if (selection.accountId === ALL_ACCOUNTS) {
    return accounts.map((a) => ({ accountId: a.id, scope: { kind: "all" } }));
  }
  return accounts.some((a) => a.id === selection.accountId)
    ? [{ accountId: selection.accountId, scope: selection.scope }]
    : [];
}

/** Cache key of the pages of a source for a search and an order. */
export function sourceKey(source: Source, sort: RepoSort, query: string): string {
  return `${source.accountId}|${scopeKey(source.scope)}|${sort}|${query.trim().toLowerCase()}`;
}

/**
 * `host/path` (lowercase, no port, no `.git`) of a repository URL, `null` when it has no
 * `owner/repo` path. Mirrors the keys the backend computes for the remotes of local clones.
 */
export function repoKey(url: string): string | null {
  const text = url.trim();
  const web = /^https?:\/\/(?:[^/@]*@)?([^/:]+)(?::\d+)?\/(.+)$/i.exec(text);
  const scp = /^(?:[^@/\s]+@)?([^/:\s]{2,}):(?!\/\/)(.+)$/.exec(text);
  const ssh = /^(?:ssh|git|git\+ssh|ssh\+git):\/\/(?:[^/@]*@)?([^/:]+)(?::\d+)?\/(.+)$/i.exec(text);
  const m = web ?? ssh ?? scp;
  if (!m) return null;
  const path = m[2]
    .split(/[?#]/)[0]
    .replace(/^\/+|\/+$/g, "")
    .replace(/\.git$/i, "");
  if (
    path.split("/").length < 2 ||
    path.split("/").some((s) => s === "" || s === "." || s === "..")
  ) {
    return null;
  }
  return `${m[1]}/${path}`.toLowerCase();
}

/** Local path of each hosting repository (`repoKey`) found among the local clones. */
export function localCloneIndex(clones: readonly LocalClone[]): Record<string, string> {
  const index: Record<string, string> = {};
  for (const clone of clones) {
    for (const key of clone.keys) if (!(key in index)) index[key] = clone.path;
  }
  return index;
}

/** Path of the local clone of `repo`, `null` when there is none. */
export function findLocalClone(
  index: Readonly<Record<string, string>>,
  repo: Pick<RepoSummary, "webUrl" | "cloneHttps">,
): string | null {
  for (const url of [repo.webUrl, repo.cloneHttps]) {
    const key = repoKey(url);
    const found = key !== null && key in index ? index[key] : undefined;
    if (found) return found;
  }
  return null;
}

export function toBrowsed(account: Account, repos: readonly RepoSummary[]): BrowsedRepo[] {
  return repos.map((r) => ({
    ...r,
    accountId: account.id,
    provider: account.provider,
    host: account.host,
  }));
}

/** Stable identity of a row: the repository on its host, per account. */
export function rowId(repo: Pick<BrowsedRepo, "accountId" | "fullName">): string {
  return `${repo.accountId}|${repo.fullName}`;
}

function timeOf(iso: string | null): number {
  const ms = iso ? Date.parse(iso) : NaN;
  return Number.isNaN(ms) ? 0 : ms;
}

/** Most recently updated first, or by full name. Does not modify its input. */
export function sortRepos<T extends RepoSummary>(repos: readonly T[], sort: RepoSort): T[] {
  const copy = [...repos];
  if (sort === "name") {
    return copy.sort((a, b) =>
      a.fullName.localeCompare(b.fullName, undefined, { sensitivity: "base" }),
    );
  }
  return copy.sort((a, b) => timeOf(b.updatedAt) - timeOf(a.updatedAt));
}

export function filterRepos<T extends RepoSummary>(repos: readonly T[], filters: RepoFilters): T[] {
  return repos.filter(
    (r) => !(filters.hideForks && r.fork) && !(filters.hideArchived && r.archived),
  );
}

/**
 * Merges the repositories of several listings: the same hosting repository seen through two
 * accounts shows once (the first listing wins).
 */
export function mergeBrowsed(
  lists: readonly (readonly BrowsedRepo[])[],
  sort: RepoSort,
): BrowsedRepo[] {
  const seen = new Set<string>();
  const merged: BrowsedRepo[] = [];
  for (const list of lists) {
    for (const repo of list) {
      const id = repoKey(repo.webUrl) ?? rowId(repo);
      if (seen.has(id)) continue;
      seen.add(id);
      merged.push(repo);
    }
  }
  return sortRepos(merged, sort);
}

/** "3 h ago" style text of an ISO timestamp, empty when it is missing or invalid. */
export function updatedLabel(
  iso: string | null,
  nowMs: number,
  locale: string,
  translate: (key: MessageKey, params?: Record<string, string | number>) => string,
): string {
  const ms = timeOf(iso);
  return ms === 0 ? "" : formatDate(ms / 1000, nowMs, locale, translate);
}

/** Folder one-click clones go to: the setting, or the default one. */
export function cloneParent(setting: string, fallback: string): string {
  return setting.trim() !== "" ? setting.trim() : fallback;
}

/** Option label of a namespace: its name, with the slug when they differ. */
export function namespaceLabel(ns: Namespace): string {
  return ns.name && ns.name !== ns.slug ? `${ns.name} (${ns.slug})` : ns.slug;
}

export interface NewRepoForm {
  name: string;
  /** `null` is the user's own space. */
  namespaceSlug: string | null;
  provider: ProviderId;
}

/** Whether a new repository form can be submitted (Bitbucket always needs a workspace). */
export function newRepoReady(form: NewRepoForm): boolean {
  const name = form.name.trim();
  if (name === "" || /[\\/]/.test(name) || name.startsWith(".") || name.endsWith(".")) return false;
  if (form.provider === "bitbucket" && !form.namespaceSlug) return false;
  return true;
}

/** Name suggested for a repository published from a folder: letters, digits, `-`, `_`, `.`. */
export function suggestRepoName(folderName: string): string {
  return folderName
    .trim()
    .replace(/[^A-Za-z0-9._-]+/g, "-")
    .replace(/^[-.]+|[-.]+$/g, "");
}

/** i18n key to explain a failed create call, with the scopes it needs. */
export function createErrorKey(error: unknown): MessageKey | null {
  return errorKind(error) === "insufficientScopes" ? "remotes.new.error.scopes" : null;
}
