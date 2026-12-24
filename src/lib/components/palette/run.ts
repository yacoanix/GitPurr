/** Runs a palette entry through the same store functions the rest of the UI uses. */
import type { PaletteTarget } from "./items.ts";
import { runShortcut } from "#lib/stores/appactions.ts";
import { switchToRemoteAndPull } from "#lib/stores/branchactions.ts";
import { revealTag } from "#lib/stores/goto.ts";
import { runToolbarAction } from "#lib/stores/menuactions.ts";
import { getRepoOps } from "#lib/stores/ops.svelte.ts";
import { activate, activeTab, openRepo } from "#lib/stores/repos.svelte.ts";
import { openSettings } from "#lib/stores/settings.svelte.ts";
import { shortcutById } from "#lib/stores/shortcuts.ts";

export async function runPaletteTarget(target: PaletteTarget): Promise<void> {
  const tab = activeTab();
  switch (target.kind) {
    case "shortcut": {
      const shortcut = shortcutById(target.id);
      runShortcut({ shortcut, combo: shortcut.combos[0] });
      return;
    }
    case "toolbar":
      if (tab) await runToolbarAction(tab.id, target.id);
      return;
    case "branch": {
      if (!tab) return;
      const ops = getRepoOps(tab.id);
      if (ops.locked) return;
      if (target.remote) await switchToRemoteAndPull(tab.id, target.name);
      else await ops.checkout(target.name);
      return;
    }
    case "tag":
      if (tab) await revealTag(tab.id, target.name, target.sha);
      return;
    case "tab":
      activate(target.id);
      return;
    case "recentRepo":
      await openRepo(target.path);
      return;
    case "settings":
      openSettings(target.section);
      return;
  }
}
