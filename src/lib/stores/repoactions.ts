import { open } from "@tauri-apps/plugin-dialog";
import { t } from "#lib/i18n/index.ts";
import { openExternal } from "#lib/api/system.ts";
import { notify } from "#lib/stores/ops.svelte.ts";
import { openRepo } from "#lib/stores/repos.svelte.ts";
import { cloneRepo, localPathOf, targetFolder } from "#lib/stores/repobrowser.svelte.ts";
import type { BrowsedRepo } from "#lib/stores/repobrowser.ts";

/** Opens the local clone when there is one, otherwise clones into the default folder. */
export async function primaryAction(repo: BrowsedRepo): Promise<void> {
  const local = localPathOf(repo);
  if (local) await openRepo(local);
  else await cloneRepo(repo);
}

/** Asks for a folder and clones there. */
export async function cloneToFolder(repo: BrowsedRepo): Promise<void> {
  const picked = await open({
    directory: true,
    multiple: false,
    title: t("remotes.cloneTo.pick"),
    defaultPath: targetFolder() || undefined,
  });
  if (typeof picked === "string") await cloneRepo(repo, picked);
}

export function openInBrowser(repo: BrowsedRepo): void {
  void openExternal(repo.webUrl).catch(() => {});
}

export async function copyCloneUrl(repo: BrowsedRepo, kind: "https" | "ssh"): Promise<void> {
  const url = kind === "ssh" ? repo.cloneSsh : repo.cloneHttps;
  if (!url) return;
  try {
    await navigator.clipboard.writeText(url);
    notify(t("remotes.copied"));
  } catch {
    // Clipboard unavailable: nothing to do.
  }
}
