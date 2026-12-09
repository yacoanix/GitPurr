import { onProgress } from "$lib/api/remote";
import { onRepoChanged } from "$lib/api/status";
import { t } from "$lib/i18n";
import { AutoFetchScheduler } from "$lib/stores/autofetch";
import { autoFetch } from "$lib/stores/network.svelte";
import { prefs } from "$lib/stores/prefs.svelte";
import { applyProgress } from "$lib/stores/progress.svelte";
import { activeTab } from "$lib/stores/repos.svelte";
import { handleOpsChanged, warn } from "$lib/stores/ops.svelte";
import { handleRepoChanged, refreshStatus } from "$lib/stores/status.svelte";

/**
 * Wires the backend file watcher and window focus to the status stores.
 * Returns a function that removes the listeners.
 */
export function initRepoEvents(): () => void {
  let disposed = false;
  let unlisten: (() => void) | undefined;
  void onRepoChanged((event) => {
    handleRepoChanged(event);
    handleOpsChanged(event);
  })
    .then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    })
    .catch(() => {
      // Not running inside Tauri (tests, plain browser): nothing to listen to.
    });

  let unlistenProgress: (() => void) | undefined;
  void onProgress(applyProgress)
    .then((fn) => {
      if (disposed) fn();
      else unlistenProgress = fn;
    })
    .catch(() => {
      // Not running inside Tauri.
    });

  const scheduler = new AutoFetchScheduler({
    activePath: () => activeTab()?.id ?? null,
    intervalMinutes: () => prefs.autoFetchMinutes,
    fetch: autoFetch,
    onWarning: () => warn(t("autofetch.failing")),
  });
  scheduler.start();

  const onFocus = (): void => {
    scheduler.setFocused(true);
    const tab = activeTab();
    if (tab) refreshStatus(tab.id);
  };
  const onBlur = (): void => scheduler.setFocused(false);
  window.addEventListener("focus", onFocus);
  window.addEventListener("blur", onBlur);

  return () => {
    disposed = true;
    unlisten?.();
    unlistenProgress?.();
    scheduler.stop();
    window.removeEventListener("focus", onFocus);
    window.removeEventListener("blur", onBlur);
  };
}
