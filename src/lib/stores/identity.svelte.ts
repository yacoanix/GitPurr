import { repoIdentityStatus, setRepoAccount, type RepoIdentityStatus } from "#lib/api/identity.ts";
import { errorMessage } from "#lib/api/repo.ts";
import { setRepoIdentity } from "#lib/api/system.ts";
import { getRepoCommit } from "#lib/stores/commit.svelte.ts";
import { identityAmbiguous, identityMismatch } from "#lib/stores/identity.ts";
import { prefs, savePrefs } from "#lib/stores/prefs.svelte.ts";
import { getOrCreate } from "#lib/stores/registry.svelte.ts";

/** Account identity check of one repository. */
export class RepoIdentity {
  readonly path: string;
  status = $state.raw<RepoIdentityStatus | null>(null);
  busy = $state(false);
  error = $state<string | null>(null);

  constructor(path: string) {
    this.path = path;
  }

  /** The repository commits as someone else than its account expects, and was not ignored. */
  get mismatch(): boolean {
    return identityMismatch(this.status, this.path, prefs.identityIgnored);
  }

  /** The user must say which account owns the repository (and has not dismissed the question). */
  get ambiguous(): boolean {
    return identityAmbiguous(this.status, this.path, prefs.identityIgnored);
  }

  /** Warnings for this repository were dismissed. */
  get ignored(): boolean {
    return prefs.identityIgnored.includes(this.path);
  }

  async refresh(): Promise<void> {
    try {
      this.status = await repoIdentityStatus(this.path);
    } catch {
      // No hosting account or unreadable repository: nothing to compare against.
      this.status = null;
    }
  }

  /** Writes the account identity into the repository's own git config. */
  async apply(): Promise<boolean> {
    const expected = this.status?.expected;
    if (!expected) return false;
    this.busy = true;
    this.error = null;
    try {
      await setRepoIdentity(this.path, expected.name, expected.email);
      await Promise.all([this.refresh(), getRepoCommit(this.path).loadIdentity()]);
      return true;
    } catch (e) {
      this.error = errorMessage(e);
      return false;
    } finally {
      this.busy = false;
    }
  }

  /** Binds the repository to an account (`null`: automatic) and rechecks. */
  async bind(accountId: string | null): Promise<boolean> {
    this.busy = true;
    this.error = null;
    try {
      await setRepoAccount(this.path, accountId);
      await this.refresh();
      return true;
    } catch (e) {
      this.error = errorMessage(e);
      return false;
    } finally {
      this.busy = false;
    }
  }

  /** Binds the repository to the account and, when it commits as someone else, fixes that too. */
  async chooseAccount(accountId: string): Promise<void> {
    if (!(await this.bind(accountId))) return;
    if (this.status && !this.status.matches) await this.apply();
  }

  /** Warns about this repository again. */
  unignore(): void {
    prefs.identityIgnored = prefs.identityIgnored.filter((p) => p !== this.path);
    savePrefs();
  }

  /** Stops warning about this repository. */
  ignore(): void {
    if (!prefs.identityIgnored.includes(this.path)) {
      prefs.identityIgnored = [...prefs.identityIgnored, this.path];
      savePrefs();
    }
  }
}

// eslint-disable-next-line svelte/prefer-svelte-reactivity
const registry = new Map<string, RepoIdentity>();

export function getRepoIdentity(path: string): RepoIdentity {
  return getOrCreate(registry, path, () => new RepoIdentity(path));
}

/** Rechecks every known repository (accounts or global identity changed). */
export async function refreshIdentityEverywhere(): Promise<void> {
  await Promise.all(
    [...registry.values()].map(async (r) => {
      await Promise.all([r.refresh(), getRepoCommit(r.path).loadIdentity()]);
    }),
  );
}

/** Drops state of repositories that are no longer open. */
export function pruneIdentity(openPaths: string[]): void {
  for (const path of [...registry.keys()]) {
    if (!openPaths.includes(path)) registry.delete(path);
  }
}

/** Test helper. */
export function resetIdentity(): void {
  registry.clear();
}
