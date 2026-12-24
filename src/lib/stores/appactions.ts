import { open } from "@tauri-apps/plugin-dialog";
import { cycleTab, tabForDigit } from "#lib/components/layout/tabs.ts";
import {
  activate,
  activeTab,
  closeTab,
  hideBrowser,
  hideWelcome,
  isAwayFromTabs,
  openRepo,
  refreshRefs,
  repos,
  showBrowser,
  showWelcome,
} from "#lib/stores/repos.svelte.ts";
import { dialogs } from "#lib/stores/dialogs.svelte.ts";
import { cleanupUi } from "#lib/stores/cleanup.svelte.ts";
import { openClone, openNewRepo, repoDialogs } from "#lib/stores/repodialogs.svelte.ts";
import { firstRun } from "#lib/stores/firstrun.svelte.ts";
import { promptGoTo, runGoToHead } from "#lib/stores/goto.ts";
import { rebaseUi } from "#lib/stores/rebase.svelte.ts";
import { menuState } from "#lib/stores/menu.svelte.ts";
import { createBranchFromHead, runToolbarAction } from "#lib/stores/menuactions.ts";
import { getHistory } from "#lib/stores/history.svelte.ts";
import { getRepoOps, opsUi } from "#lib/stores/ops.svelte.ts";
import { toggleDetail, toggleSidebar } from "#lib/stores/layout.ts";
import { settingsUi, toggleSettings, toggleShortcuts } from "#lib/stores/settings.svelte.ts";
import {
  isTypingTarget,
  resolveShortcut,
  tabDigit,
  type Match,
  type ShortcutId,
} from "#lib/stores/shortcuts.ts";

/** Opens the folder picker and opens the chosen repository. */
export async function pickAndOpenRepo(): Promise<void> {
  const selected = await open({ directory: true, multiple: false });
  if (typeof selected === "string") await openRepo(selected);
}

function activateOffset(dir: 1 | -1): void {
  const next = cycleTab(
    repos.tabs.map((tab) => tab.id),
    isAwayFromTabs() ? null : repos.activeId,
    dir,
  );
  if (next) activate(next);
}

/** Reloads refs, graph, status and operation state of the active repository. */
export async function refreshActive(): Promise<void> {
  const tab = activeTab();
  if (!tab) return;
  await Promise.all([refreshRefs(tab.id), getRepoOps(tab.id).refreshAll()]);
}

/** Runs the action of a shortcut. Returns false when it is not available right now. */
export function runShortcut(match: Match): boolean {
  const id: ShortcutId = match.shortcut.id;
  const tab = activeTab();
  const ops = tab ? getRepoOps(tab.id) : null;
  const idle = !!tab && !!ops && !ops.busy && !isAwayFromTabs();
  const free = idle && !ops?.locked;
  switch (id) {
    case "openRepo":
      void pickAndOpenRepo();
      return true;
    case "cloneRepo":
      openClone();
      return true;
    case "remoteRepos":
      showBrowser();
      return true;
    case "newRepo":
      openNewRepo();
      return true;
    case "goHead":
      if (tab && !isAwayFromTabs()) void runGoToHead(tab.id);
      return true;
    case "goTo":
      if (tab && !isAwayFromTabs()) void promptGoTo(tab.id);
      return true;
    case "fileHistory":
      if (tab && !isAwayFromTabs()) void getHistory(tab.id).openPicker();
      return true;
    case "newTab":
      showWelcome();
      return true;
    case "closeTab":
      if (repos.browserOpen) hideBrowser();
      else if (repos.welcomeOpen && repos.tabs.length > 0) hideWelcome();
      else if (tab) closeTab(tab.id);
      return true;
    case "nextTab":
      activateOffset(1);
      return true;
    case "prevTab":
      activateOffset(-1);
      return true;
    case "goTab": {
      const target = tabForDigit(
        repos.tabs.map((tb) => tb.id),
        tabDigit(match.combo),
      );
      if (target) activate(target);
      return true;
    }
    case "refresh":
      void refreshActive();
      return true;
    case "fetch":
      if (idle && tab) void runToolbarAction(tab.id, "fetch-all");
      return true;
    case "pull":
      if (free && tab) void runToolbarAction(tab.id, "pull");
      return true;
    case "push":
      if (idle && tab) void runToolbarAction(tab.id, "push");
      return true;
    case "newBranch":
      if (free && tab) void createBranchFromHead(tab.id);
      return true;
    case "stash":
      if (free && tab) void runToolbarAction(tab.id, "stash");
      return true;
    case "popStash":
      if (free && tab && (tab.refs?.stashes.length ?? 0) > 0) void runToolbarAction(tab.id, "pop");
      return true;
    case "undo":
      if (free && tab && ops?.undoInfo.undo) void runToolbarAction(tab.id, "undo");
      return true;
    case "redo":
      if (free && tab && ops?.undoInfo.redo) void runToolbarAction(tab.id, "redo");
      return true;
    case "toggleSidebar":
      toggleSidebar();
      return true;
    case "toggleDetail":
      toggleDetail();
      return true;
    case "settings":
      toggleSettings();
      return true;
    case "shortcuts":
      toggleShortcuts();
      return true;
    default:
      return false;
  }
}

/** Global keydown handler: resolves and runs the shortcut, unless a modal owns the keyboard. */
export function handleKeydown(event: KeyboardEvent): void {
  if (event.defaultPrevented || event.isComposing) return;
  const match = resolveShortcut(event, isTypingTarget(event.target as HTMLElement | null));
  if (!match) return;
  const id = match.shortcut.id;
  if (
    dialogs.prompt ||
    dialogs.confirm ||
    dialogs.choice ||
    repoDialogs.clone ||
    repoDialogs.newRepo ||
    repoDialogs.remoteRepo ||
    cleanupUi.path ||
    firstRun.blocking ||
    firstRun.identityOpen ||
    rebaseUi.editor ||
    opsUi.error ||
    menuState.current
  ) {
    return;
  }
  // The settings and help dialogs only react to their own toggle.
  if (settingsUi.open && id !== "settings") return;
  if (settingsUi.shortcuts && id !== "shortcuts") return;
  if (runShortcut(match)) event.preventDefault();
}
