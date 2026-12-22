import { errorMessage } from "#lib/api/repo.ts";
import { findOtherInstalls, uninstallOtherInstall, type OtherInstall } from "#lib/api/updater.ts";
import { installKey, visibleInstalls } from "./installs";
import { prefs, savePrefs } from "./prefs.svelte";

interface InstallsState {
  /** Other GitPurr installs found on startup (Windows), minus the dismissed ones. */
  others: OtherInstall[];
  /** Path being uninstalled. */
  busy: string | null;
  error: string | null;
}

export const installs: InstallsState = $state({ others: [], busy: null, error: null });

/** Looks for other GitPurr installs; failures are ignored (it is only a hint). */
export async function checkOtherInstalls(): Promise<void> {
  try {
    installs.others = visibleInstalls(await findOtherInstalls(), prefs.dismissedInstalls);
  } catch (e) {
    console.warn("Install check failed:", e);
  }
}

/** Hides the warning for `path` for good (remembered in the preferences). */
export function dismissInstall(path: string): void {
  if (!prefs.dismissedInstalls.some((p) => installKey(p) === installKey(path))) {
    prefs.dismissedInstalls = [...prefs.dismissedInstalls, path];
    savePrefs();
  }
  installs.others = installs.others.filter((i) => installKey(i.path) !== installKey(path));
}

/** Runs the other install's uninstaller, then hides the warning. */
export async function uninstallInstall(path: string): Promise<void> {
  if (installs.busy) return;
  installs.busy = path;
  installs.error = null;
  try {
    await uninstallOtherInstall(path);
    installs.others = installs.others.filter((i) => installKey(i.path) !== installKey(path));
  } catch (e) {
    installs.error = errorMessage(e);
  } finally {
    installs.busy = null;
  }
}
