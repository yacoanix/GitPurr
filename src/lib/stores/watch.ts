import { onRepoChanged } from "$lib/api/status";
import { activeTab } from "$lib/stores/repos.svelte";
import { handleOpsChanged } from "$lib/stores/ops.svelte";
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

  const onFocus = (): void => {
    const tab = activeTab();
    if (tab) refreshStatus(tab.id);
  };
  window.addEventListener("focus", onFocus);

  return () => {
    disposed = true;
    unlisten?.();
    window.removeEventListener("focus", onFocus);
  };
}
