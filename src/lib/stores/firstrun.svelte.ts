import { errorMessage } from "$lib/api/repo";
import { gitCheck, setGitIdentity, type GitCheck } from "$lib/api/system";
import { IDENTITY_SKIPPED_KEY, needsIdentity } from "./firstrun";

interface FirstRunState {
  /** git is missing: a blocking screen replaces the app. */
  blocking: boolean;
  /** The "set your identity" dialog is open. */
  identityOpen: boolean;
  check: GitCheck | null;
  error: string | null;
}

export const firstRun: FirstRunState = $state({
  blocking: false,
  identityOpen: false,
  check: null,
  error: null,
});

function skipped(): boolean {
  try {
    return globalThis.localStorage?.getItem(IDENTITY_SKIPPED_KEY) === "1";
  } catch {
    return false;
  }
}

/** Checks git and the global identity at startup. Never throws. */
export async function runStartupChecks(): Promise<void> {
  try {
    const check = await gitCheck();
    firstRun.check = check;
    firstRun.blocking = !check.available;
    firstRun.identityOpen = needsIdentity(check) && !skipped();
  } catch {
    // Not running inside Tauri: nothing to check.
  }
}

/** Re-checks after the user installed git. */
export async function recheckGit(): Promise<void> {
  await runStartupChecks();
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
