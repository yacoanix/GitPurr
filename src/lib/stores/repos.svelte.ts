import {
  errorMessage,
  getLaunchPaths,
  listRefs,
  openRepository,
  type RefsInfo,
  type RepoInfo,
} from "#lib/api/repo.ts";
import { unloadGraph } from "#lib/api/graph.ts";
import { listRemotes, type RemoteInfo } from "#lib/api/remote.ts";
import { unwatchRepo, watchRepo } from "#lib/api/status.ts";
import { t } from "#lib/i18n/index.ts";
import { othersOf, reorderIds, rightOf } from "#lib/components/layout/tabs.ts";
import { prefs } from "#lib/stores/prefs.svelte.ts";

export interface RepoTab {
  /** Same as `info.path`: unique per open repository. */
  id: string;
  info: RepoInfo;
  refs: RefsInfo | null;
  /** Configured remotes (also those without any branch yet). */
  remotes: RemoteInfo[];
}

interface ReposState {
  tabs: RepoTab[];
  activeId: string | null;
  /** When true the welcome view is shown even though tabs exist. */
  welcomeOpen: boolean;
  /** When true the remote repositories browser is shown instead of the active tab. */
  browserOpen: boolean;
  error: string | null;
}

export const STORAGE_KEY = "gitpurr.tabs";

export const repos: ReposState = $state({
  tabs: [],
  activeId: null,
  welcomeOpen: false,
  browserOpen: false,
  error: null,
});

export function activeTab(): RepoTab | null {
  return repos.tabs.find((tab) => tab.id === repos.activeId) ?? null;
}

export function showWelcome(): void {
  repos.welcomeOpen = true;
  repos.browserOpen = false;
}

/** Shows the remote repositories browser as a full-window view. */
export function showBrowser(): void {
  repos.browserOpen = true;
  repos.welcomeOpen = false;
}

export function hideBrowser(): void {
  repos.browserOpen = false;
}

/** True while a full-window view (welcome or repository browser) replaces the repository. */
export function isWelcomeView(): boolean {
  return repos.tabs.length === 0 || repos.welcomeOpen || repos.browserOpen || activeTab() === null;
}

/** True while no repository tab is what the main area shows. */
export function isAwayFromTabs(): boolean {
  return repos.welcomeOpen || repos.browserOpen;
}

/** Leaves the welcome screen (if tabs exist). */
export function hideWelcome(): void {
  repos.welcomeOpen = false;
}

/** Moves a tab to a new position; the order is persisted. */
export function moveTab(id: string, to: number): void {
  const ids = repos.tabs.map((tab) => tab.id);
  const next = reorderIds(ids, id, to);
  if (next.every((value, i) => value === ids[i])) return;
  repos.tabs = next.map((tabId) => repos.tabs.find((tab) => tab.id === tabId)!);
  persist();
}

/** Closes every tab but `id`. */
export function closeOthers(id: string): void {
  for (const other of othersOf(
    repos.tabs.map((tab) => tab.id),
    id,
  ))
    closeTab(other);
  activate(id);
}

/** Closes the tabs to the right of `id`. */
export function closeToRight(id: string): void {
  for (const other of rightOf(
    repos.tabs.map((tab) => tab.id),
    id,
  ))
    closeTab(other);
}

export function activate(id: string): void {
  if (repos.tabs.some((tab) => tab.id === id)) {
    repos.activeId = id;
    repos.welcomeOpen = false;
    repos.browserOpen = false;
    persist();
  }
}

export function dismissError(): void {
  repos.error = null;
}

function persist(): void {
  try {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({ paths: repos.tabs.map((tab) => tab.id), active: repos.activeId }),
    );
  } catch {
    // Storage unavailable: persistence is best-effort.
  }
}

/** Opens `path` (or activates its tab). Throws on failure; no UI feedback. */
async function open(path: string): Promise<RepoTab> {
  return register(await openRepository(path)).tab;
}

/** Adds (or refreshes) the tab of an opened repository. `refs` settles when its refs are loaded. */
function register(info: RepoInfo): { tab: RepoTab; refs: Promise<void> } {
  // Start (or keep) the file watcher; auto-refresh is best-effort.
  void watchRepo(info.path).catch(() => {});
  const existing = repos.tabs.find((tab) => tab.id === info.path);
  if (existing) {
    existing.info = info;
    activate(existing.id);
    return { tab: existing, refs: Promise.resolve() };
  }
  repos.tabs.push({ id: info.path, info, refs: null, remotes: [] });
  const tab = repos.tabs[repos.tabs.length - 1];
  activate(tab.id);
  return { tab, refs: loadRefs(tab.id, false) };
}

/** Opens a repository, reporting failures through `repos.error`. Returns the tab or `null`. */
export async function openRepo(path: string): Promise<RepoTab | null> {
  try {
    const tab = await open(path);
    repos.error = null;
    return tab;
  } catch (e) {
    repos.error = t("error.open", { message: errorMessage(e) });
    return null;
  }
}

async function loadRefs(id: string, report: boolean): Promise<void> {
  try {
    const refs = await listRefs(id);
    let remotes: RemoteInfo[] | null = null;
    try {
      remotes = await listRemotes(id);
    } catch {
      // The remote list is optional; branches still load.
    }
    const tab = repos.tabs.find((tb) => tb.id === id);
    if (tab) {
      tab.refs = refs;
      if (remotes) tab.remotes = remotes;
    }
  } catch (e) {
    if (report) repos.error = t("error.refs", { message: errorMessage(e) });
  }
}

// eslint-disable-next-line svelte/prefer-svelte-reactivity
const refsRuns = new Map<string, { promise: Promise<void>; dirty: boolean }>();

/**
 * Reloads refs (and HEAD info) of a tab. Single-flight per tab: calls made while a reload runs
 * collapse into one trailing reload instead of stacking backend work.
 */
export function refreshRefs(id: string): Promise<void> {
  const running = refsRuns.get(id);
  if (running) {
    running.dirty = true;
    return running.promise;
  }
  const entry = { promise: Promise.resolve(), dirty: false };
  entry.promise = (async () => {
    try {
      do {
        entry.dirty = false;
        await refreshRefsOnce(id);
      } while (entry.dirty);
    } finally {
      refsRuns.delete(id);
    }
  })();
  refsRuns.set(id, entry);
  return entry.promise;
}

async function refreshRefsOnce(id: string): Promise<void> {
  const tab = repos.tabs.find((tb) => tb.id === id);
  if (!tab) return;
  try {
    tab.info = await openRepository(tab.info.path);
  } catch (e) {
    repos.error = t("error.refs", { message: errorMessage(e) });
    return;
  }
  await loadRefs(id, true);
}

export function closeTab(id: string): void {
  const index = repos.tabs.findIndex((tab) => tab.id === id);
  if (index === -1) return;
  repos.tabs.splice(index, 1);
  void unloadGraph(id).catch(() => {});
  void unwatchRepo(id).catch(() => {});
  if (repos.activeId === id) {
    const next = repos.tabs[Math.min(index, repos.tabs.length - 1)];
    repos.activeId = next?.id ?? null;
  }
  if (repos.tabs.length === 0) repos.welcomeOpen = false;
  persist();
}

/**
 * Reopens the tabs saved in localStorage, silently skipping those that fail. Repositories are
 * opened in parallel but the tabs keep their saved order; resolves once the refs of the active
 * tab are loaded (the others keep loading in the background).
 */
export async function restoreTabs(): Promise<void> {
  if (!prefs.openLastTabs) return;
  let saved: { paths?: unknown; active?: unknown };
  try {
    saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") ?? {};
  } catch {
    return;
  }
  if (!Array.isArray(saved.paths)) return;
  const paths = saved.paths.filter((path): path is string => typeof path === "string");
  const opened = await Promise.allSettled(paths.map((path) => openRepository(path)));
  const refs: Record<string, Promise<void>> = {};
  for (const result of opened) {
    // Repository moved or deleted since last run: skipped.
    if (result.status !== "fulfilled") continue;
    refs[result.value.path] = register(result.value).refs;
  }
  if (typeof saved.active === "string") activate(saved.active);
  const active = repos.activeId ? refs[repos.activeId] : undefined;
  if (active) await active;
}

/** Test helper: resets all state. */
export function resetRepos(): void {
  repos.tabs = [];
  repos.activeId = null;
  repos.welcomeOpen = false;
  repos.browserOpen = false;
  repos.error = null;
}

/** Opens repositories in order (the last one ends up active). Failures show the error toast. */
export async function openPaths(paths: string[]): Promise<void> {
  for (const path of paths) await openRepo(path);
}

/** Opens the repositories passed on the command line, if any. Never throws. */
export async function openLaunchPaths(): Promise<void> {
  try {
    await openPaths(await getLaunchPaths());
  } catch {
    // Not running inside Tauri or no launch paths available.
  }
}
