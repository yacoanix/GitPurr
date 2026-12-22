import { errorMessage } from "#lib/api/repo.ts";
import { open } from "@tauri-apps/plugin-dialog";
import {
  gitCheck,
  gitInstall,
  gitInstallPlan,
  gitRecheck,
  onGitInstallProgress,
  setGitIdentity,
  setGitPath,
  type GitCheck,
  type InstallPlan,
} from "#lib/api/system.ts";
import { IDENTITY_SKIPPED_KEY, needsIdentity, progressText } from "./firstrun";

interface FirstRunState {
  /** git is missing: a blocking screen replaces the app. */
  blocking: boolean;
  /** The "set your identity" dialog is open. */
  identityOpen: boolean;
  check: GitCheck | null;
  error: string | null;
  /** The outdated-git banner was closed (or "continue anyway" was pressed). */
  outdatedDismissed: boolean;
  /** How git can be installed here; `null` until asked. */
  plan: InstallPlan | null;
  installing: boolean;
  installLine: string;
  /** Error of the last install or locate attempt. */
  setupError: string | null;
}

export const firstRun: FirstRunState = $state({
  blocking: false,
  identityOpen: false,
  check: null,
  error: null,
  outdatedDismissed: false,
  plan: null,
  installing: false,
  installLine: "",
  setupError: null,
});

function skipped(): boolean {
  try {
    return globalThis.localStorage?.getItem(IDENTITY_SKIPPED_KEY) === "1";
  } catch {
    return false;
  }
}

function applyCheck(check: GitCheck): void {
  firstRun.check = check;
  firstRun.blocking = !check.available;
  firstRun.identityOpen = needsIdentity(check) && !skipped();
}

/** Checks git and the global identity at startup. Never throws. */
export async function runStartupChecks(): Promise<void> {
  try {
    applyCheck(await gitCheck());
    if (firstRun.blocking) firstRun.plan = await gitInstallPlan().catch(() => null);
  } catch {
    // Not running inside Tauri: nothing to check.
  }
}

/** Looks for git again without a restart (fresh PATH, known locations). */
export async function recheckGit(): Promise<void> {
  try {
    firstRun.setupError = null;
    applyCheck(await gitRecheck());
  } catch {
    // Not running inside Tauri.
  }
}

/** Installs git (winget / pkexec) and continues into the app on success. */
export async function installGit(): Promise<void> {
  firstRun.installing = true;
  firstRun.installLine = "";
  firstRun.setupError = null;
  let unlisten: (() => void) | null = null;
  try {
    unlisten = await onGitInstallProgress((line) => {
      firstRun.installLine = progressText(line);
    });
    applyCheck(await gitInstall());
  } catch (e) {
    firstRun.setupError = errorMessage(e);
  } finally {
    unlisten?.();
    firstRun.installing = false;
  }
}

/** Lets the user pick a git executable; returns true when it was accepted. */
export async function locateGit(): Promise<boolean> {
  try {
    const picked = await open({ multiple: false, directory: false });
    if (typeof picked !== "string") return false;
    firstRun.setupError = null;
    await setGitPath(picked);
    await recheckGit();
    return true;
  } catch (e) {
    firstRun.setupError = errorMessage(e);
    return false;
  }
}

export function dismissOutdated(): void {
  firstRun.outdatedDismissed = true;
}

/** Writes the global identity and closes the dialog; returns false (with `error`) on failure. */
export async function saveIdentity(name: string, email: string): Promise<boolean> {
  try {
    await setGitIdentity(name.trim(), email.trim());
    firstRun.error = null;
    firstRun.identityOpen = false;
    if (firstRun.check) firstRun.check.identity = { name: name.trim(), email: email.trim() };
    return true;
  } catch (e) {
    firstRun.error = errorMessage(e);
    return false;
  }
}

/** Closes the dialog and does not ask again. */
export function skipIdentity(): void {
  firstRun.identityOpen = false;
  try {
    globalThis.localStorage?.setItem(IDENTITY_SKIPPED_KEY, "1");
  } catch {
    // Best-effort.
  }
}
