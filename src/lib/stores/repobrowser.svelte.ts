import {
  defaultCloneFolder,
  ensureDirectory,
  listAccountNamespaces,
  listAccountRepos,
  listLocalClones,
  type Account,
  type Namespace,
  type RepoSummary,
  type RepoSort,
} from "#lib/api/integrations.ts";
import { cancelClone } from "#lib/api/clone.ts";
import { errorMessage } from "#lib/api/repo.ts";
import { t } from "#lib/i18n/index.ts";
import {
  cloneErrorMessage,
  deriveFolderName,
  errorKind,
  joinPath,
} from "#lib/components/common/clone.ts";
import { newCloneId, runClone } from "#lib/components/common/clonejob.ts";
import { accounts, loadAccounts } from "#lib/stores/accounts.svelte.ts";
import {
  REPO_SEARCH_DELAY_MS,
  integrationErrorKey,
  mergeRepos,
  repoCloneUrl,
} from "#lib/stores/integrations.ts";
import { prefs } from "#lib/stores/prefs.svelte.ts";
import { openRepo } from "#lib/stores/repos.svelte.ts";
import {
  ALL_ACCOUNTS,
  NO_FILTERS,
  cloneParent,
  filterRepos,
  findLocalClone,
  localCloneIndex,
  mergeBrowsed,
  rowId,
  sourceKey,
  sourcesFor,
  toBrowsed,
  type BrowseSelection,
  type BrowsedRepo,
  type RepoFilters,
  type Source,
} from "#lib/stores/repobrowser.ts";

/** The pages of one source read so far (also the session cache). */
interface SourcePages {
  repos: RepoSummary[];
  page: number;
  hasMore: boolean;
}

export interface CloneState {
  jobId: string;
  percent: number | null;
}

interface BrowserState {
  selection: BrowseSelection;
  search: string;
  sort: RepoSort;
  filters: RepoFilters;
  /** Session cache: pages by `sourceKey`. */
  pages: Record<string, SourcePages>;
  /** Failures by `sourceKey`. */
  errors: Record<string, string>;
  loading: number;
  namespaces: Record<string, Namespace[]>;
  namespaceErrors: Record<string, string>;
  selectedId: string | null;
  cloning: Record<string, CloneState>;
  cloneErrors: Record<string, string>;
  defaultFolder: string;
  /** Path of the local clone of each `repoKey`. */
  local: Record<string, string>;
  initialized: boolean;
}

export const browser: BrowserState = $state({
  selection: { accountId: ALL_ACCOUNTS, scope: { kind: "all" } },
  search: "",
  sort: "updated",
  filters: { ...NO_FILTERS },
  pages: {},
  errors: {},
  loading: 0,
  namespaces: {},
  namespaceErrors: {},
  selectedId: null,
  cloning: {},
  cloneErrors: {},
  defaultFolder: "",
  local: {},
  initialized: false,
});

let epoch = 0;
let searchTimer: ReturnType<typeof setTimeout> | undefined;

/** Text of a failed provider call, friendly when the kind is known. */
export function failureText(e: unknown): string {
  const key = integrationErrorKey(errorKind(e));
  return key ? t(key) : errorMessage(e);
}

function currentSources(): Source[] {
  return sourcesFor(browser.selection, accounts.list);
}

function accountOf(id: string): Account | undefined {
  return accounts.list.find((a) => a.id === id);
}

/** Rows to show: the loaded pages of the current sources, merged, filtered and sorted. */
export function visibleRows(): BrowsedRepo[] {
  const lists: BrowsedRepo[][] = [];
  for (const source of currentSources()) {
    const account = accountOf(source.accountId);
    const pages = browser.pages[sourceKey(source, browser.sort, browser.search)];
    if (account && pages) lists.push(toBrowsed(account, pages.repos));
  }
  return filterRepos(mergeBrowsed(lists, browser.sort), browser.filters);
}

export function hasMore(): boolean {
  return currentSources().some(
    (s) => browser.pages[sourceKey(s, browser.sort, browser.search)]?.hasMore,
  );
}

/** Failures of the current sources, with the account they belong to. */
export function currentErrors(): { account: Account; message: string }[] {
  const out: { account: Account; message: string }[] = [];
  for (const source of currentSources()) {
    const message = browser.errors[sourceKey(source, browser.sort, browser.search)];
    const account = accountOf(source.accountId);
    if (message && account) out.push({ account, message });
  }
  return out;
}

export function selectedRepo(): BrowsedRepo | null {
  return visibleRows().find((r) => rowId(r) === browser.selectedId) ?? null;
}

/** Local path of the clone of `repo`, `null` when it is not cloned. */
export function localPathOf(repo: BrowsedRepo): string | null {
  return findLocalClone(browser.local, repo);
}

async function fetchSource(source: Source, nextPage: number, token: number): Promise<void> {
  const key = sourceKey(source, browser.sort, browser.search);
  browser.loading += 1;
  delete browser.errors[key];
  try {
    const page = await listAccountRepos(
      source.accountId,
      browser.search.trim() || null,
      nextPage,
      source.scope,
      browser.sort,
    );
    const previous = nextPage > 1 ? browser.pages[key]?.repos : undefined;
    browser.pages[key] = {
      repos: mergeRepos(previous ?? [], page.repos),
      page: page.page,
      hasMore: page.hasMore,
    };
  } catch (e) {
    if (token === epoch) browser.errors[key] = failureText(e);
  } finally {
    browser.loading -= 1;
  }
}

/** Reads the first page of every current source that is not cached yet. */
export async function load(): Promise<void> {
  const token = ++epoch;
  const pending = currentSources().filter(
    (s) => !browser.pages[sourceKey(s, browser.sort, browser.search)],
  );
  await Promise.all(pending.map((s) => fetchSource(s, 1, token)));
}

/** Reads the next page of the current sources that have one. */
export async function loadMore(): Promise<void> {
  const token = epoch;
  const sources = currentSources().filter(
    (s) => browser.pages[sourceKey(s, browser.sort, browser.search)]?.hasMore,
  );
  await Promise.all(
    sources.map((s) =>
      fetchSource(
        s,
        (browser.pages[sourceKey(s, browser.sort, browser.search)]?.page ?? 0) + 1,
        token,
      ),
    ),
  );
}

/** Forgets what was read for the current accounts and reads it again. */
export async function refresh(): Promise<void> {
  const ids = currentSources()
    .map((s) => s.accountId)
    .filter((id, i, all) => all.indexOf(id) === i);
  for (const key of Object.keys(browser.pages)) {
    if (ids.includes(key.split("|")[0])) delete browser.pages[key];
  }
  for (const id of ids) {
    delete browser.namespaces[id];
    void loadNamespaces(id);
  }
  await Promise.all([load(), refreshLocal()]);
}

export function select(selection: BrowseSelection): void {
  browser.selection = selection;
  browser.selectedId = null;
  void load();
}

export function setSearch(query: string): void {
  browser.search = query;
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => {
    browser.selectedId = null;
    void load();
  }, REPO_SEARCH_DELAY_MS);
}

export function setSort(sort: RepoSort): void {
  if (browser.sort === sort) return;
  browser.sort = sort;
  void load();
}

export async function loadNamespaces(accountId: string): Promise<void> {
  if (browser.namespaces[accountId]) return;
  delete browser.namespaceErrors[accountId];
  try {
    browser.namespaces[accountId] = await listAccountNamespaces(accountId);
  } catch (e) {
    browser.namespaceErrors[accountId] = failureText(e);
  }
}

/** Looks up which listed repositories already have a local clone. */
export async function refreshLocal(): Promise<void> {
  try {
    const folder = cloneParent(prefs.cloneFolder, browser.defaultFolder);
    browser.local = localCloneIndex(await listLocalClones(folder || null));
  } catch {
    // Detection is best-effort: rows simply offer "Clone".
  }
}

/** Prepares the view: accounts, the default folder and local clones; then the first listing. */
export async function initBrowser(): Promise<void> {
  if (!accounts.loaded) {
    try {
      await loadAccounts();
    } catch {
      // The sidebar shows its empty state.
    }
  }
  if (browser.defaultFolder === "") {
    try {
      browser.defaultFolder = await defaultCloneFolder();
    } catch {
      // Falls back to asking for a folder.
    }
  }
  browser.initialized = true;
  // An account that disappeared must not stay selected.
  if (browser.selection.accountId !== ALL_ACCOUNTS && !accountOf(browser.selection.accountId)) {
    browser.selection = { accountId: ALL_ACCOUNTS, scope: { kind: "all" } };
  }
  await Promise.all([load(), refreshLocal()]);
}

/** Drops the listings of an account (it was removed or reconnected). */
export function forgetAccount(accountId: string): void {
  for (const key of Object.keys(browser.pages)) {
    if (key.startsWith(`${accountId}|`)) delete browser.pages[key];
  }
  delete browser.namespaces[accountId];
}

// ------------------------------------------------------------------- cloning

/** Folder a one-click clone goes to. */
export function targetFolder(): string {
  return cloneParent(prefs.cloneFolder, browser.defaultFolder);
}

/**
 * Clones `repo` into `parent` (the default clone folder when omitted) and opens it in a tab.
 * Returns the new path, or `null` when it failed or was cancelled (the row shows the error).
 */
export async function cloneRepo(repo: BrowsedRepo, parent?: string): Promise<string | null> {
  const id = rowId(repo);
  if (browser.cloning[id]) return null;
  const folder = (parent ?? targetFolder()).trim();
  if (folder === "") {
    browser.cloneErrors[id] = t("remotes.clone.noFolder");
    return null;
  }
  const jobId = newCloneId();
  browser.cloning[id] = { jobId, percent: null };
  delete browser.cloneErrors[id];
  try {
    await ensureDirectory(folder);
    const name = deriveFolderName(repo.name) || repo.name;
    const path = await runClone(
      jobId,
      {
        url: repoCloneUrl(repo, prefs.cloneProtocol),
        parent: folder,
        name,
        branch: null,
        depth: null,
        recurseSubmodules: false,
      },
      (_phase, percent) => {
        const state = browser.cloning[id];
        if (state) state.percent = percent;
      },
    );
    await refreshLocal();
    await openRepo(path);
    return path;
  } catch (e) {
    if (errorKind(e) !== "cancelled") {
      browser.cloneErrors[id] = cloneErrorMessage(errorKind(e), errorMessage(e));
    }
    return null;
  } finally {
    delete browser.cloning[id];
  }
}

export async function cancelRowClone(repo: BrowsedRepo): Promise<void> {
  const state = browser.cloning[rowId(repo)];
  if (!state) return;
  try {
    await cancelClone(state.jobId);
  } catch {
    // The clone promise reports the outcome.
  }
}

/** Where a clone into `parent` would end up (for the confirmation toast and tooltips). */
export function cloneTarget(repo: Pick<BrowsedRepo, "name">, parent: string): string {
  return joinPath(parent, deriveFolderName(repo.name) || repo.name);
}

/** Test helper. */
export function resetBrowser(): void {
  epoch += 1;
  clearTimeout(searchTimer);
  browser.selection = { accountId: ALL_ACCOUNTS, scope: { kind: "all" } };
  browser.search = "";
  browser.sort = "updated";
  browser.filters = { ...NO_FILTERS };
  browser.pages = {};
  browser.errors = {};
  browser.loading = 0;
  browser.namespaces = {};
  browser.namespaceErrors = {};
  browser.selectedId = null;
  browser.cloning = {};
  browser.cloneErrors = {};
  browser.local = {};
  browser.initialized = false;
}
