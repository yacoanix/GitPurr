/** When each shortcut action can run; shared by the dispatcher and the command palette. */
import type { ShortcutId } from "#lib/stores/shortcuts.ts";

export interface ActionEnv {
  hasTab: boolean;
  /** The welcome screen or the repository browser is showing instead of the tab. */
  away: boolean;
  welcomeOpen: boolean;
  browserOpen: boolean;
  tabCount: number;
  /** An operation is running. */
  busy: boolean;
  /** Busy, or a merge / rebase / cherry-pick waits to be finished. */
  locked: boolean;
  stashCount: number;
  hasUpstream: boolean;
  canUndo: boolean;
  canRedo: boolean;
}

export function shortcutAvailable(id: ShortcutId, env: ActionEnv): boolean {
  const shown = env.hasTab && !env.away;
  const idle = shown && !env.busy;
  const free = idle && !env.locked;
  switch (id) {
    case "goHead":
    case "goTo":
    case "fileHistory":
      return shown;
    case "fetch":
    case "push":
      return idle;
    case "pull":
    case "newBranch":
    case "stash":
      return free;
    case "popStash":
      return free && env.stashCount > 0;
    case "undo":
      return free && env.canUndo;
    case "redo":
      return free && env.canRedo;
    default:
      return true;
  }
}
