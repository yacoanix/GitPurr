import { checkForUpdate, relaunchApp, type AvailableUpdate } from "#lib/api/updater.ts";
import { errorMessage } from "#lib/api/repo.ts";
import { prefs } from "#lib/stores/prefs.svelte.ts";

/** Delay before the startup check, so it never competes with restoring the tabs. */
export const STARTUP_CHECK_DELAY_MS = 5000;

export type UpdatePhase = "idle" | "checking" | "downloading" | "installing";
export type CheckResult = "available" | "up-to-date" | "error";

interface UpdaterState {
  phase: UpdatePhase;
  /** Version offered to the user; `null` when none or dismissed. */
  version: string | null;
  /** The offered update will ask Windows for administrator permission. */
  needsAdmin: boolean;
  /** 0..100 while downloading; `null` when the size is unknown. */
  percent: number | null;
  /** Result of the last manual check or install, for the settings dialog. */
  result: CheckResult | null;
  error: string | null;
}

export const updater: UpdaterState = $state({
  phase: "idle",
  version: null,
  needsAdmin: false,
  percent: null,
  result: null,
  error: null,
});

let pending: AvailableUpdate | null = null;

/** Percentage of a download; `null` when the total size is unknown. */
export function downloadPercent(downloaded: number, total: number | null): number | null {
  if (!total || total <= 0) return null;
  return Math.min(100, Math.round((downloaded / total) * 100));
}

/**
 * Checks the feed. A silent check (startup) only logs failures; a manual one records them
 * in `updater.error` so the UI can show them.
 */
export async function checkUpdates(silent: boolean): Promise<CheckResult> {
  if (updater.phase !== "idle") return updater.version ? "available" : "up-to-date";
  updater.phase = "checking";
  updater.error = null;
  try {
    const found = await checkForUpdate();
    pending = found;
    updater.version = found?.version ?? null;
    updater.needsAdmin = found?.needsAdmin ?? false;
    updater.result = found ? "available" : "up-to-date";
    return updater.result;
  } catch (e) {
    console.warn("Update check failed:", e);
    if (!silent) updater.error = errorMessage(e);
    updater.result = silent ? null : "error";
    return "error";
  } finally {
    updater.phase = "idle";
  }
}

/** Downloads and installs the pending update, then restarts the app. */
export async function installUpdate(): Promise<void> {
  if (!pending || updater.phase !== "idle") return;
  updater.phase = "downloading";
  updater.percent = 0;
  updater.error = null;
  try {
    await pending.install((downloaded, total) => {
      updater.percent = downloadPercent(downloaded, total);
    });
    updater.phase = "installing";
    await relaunchApp();
  } catch (e) {
    console.warn("Update install failed:", e);
    updater.error = errorMessage(e);
    updater.result = "error";
    updater.phase = "idle";
  }
}

/** Hides the offer ("Later") without forgetting the update. */
export function dismissUpdate(): void {
  if (updater.phase === "idle") updater.version = null;
}

/** Schedules the silent startup check; returns a cancel function. */
export function scheduleStartupCheck(dev: boolean, delay = STARTUP_CHECK_DELAY_MS): () => void {
  if (dev || !prefs.autoCheckUpdates) return () => {};
  const id = setTimeout(() => void checkUpdates(true), delay);
  return () => clearTimeout(id);
}
