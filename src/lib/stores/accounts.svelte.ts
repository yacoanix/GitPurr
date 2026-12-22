import {
  addAccount,
  fillMissingIdentities,
  listAccounts,
  oauthComplete,
  removeAccount,
  setDefaultAccount,
  setAccountIdentity,
  setUseForGit,
  type Account,
  type AccountIdentity,
  type ProviderId,
} from "#lib/api/integrations.ts";
import { refreshIdentityEverywhere } from "#lib/stores/identity.svelte.ts";

interface AccountsState {
  list: Account[];
  loaded: boolean;
}

/** Connected accounts, shared by the settings section and the clone dialog. */
export const accounts: AccountsState = $state({ list: [], loaded: false });

let backfilled = false;

export async function loadAccounts(): Promise<void> {
  accounts.list = await listAccounts();
  accounts.loaded = true;
  // Once per session, in the background: accounts connected before commit identities existed.
  if (!backfilled && accounts.list.some((a) => !a.commitIdentity)) {
    backfilled = true;
    void fillMissingIdentities()
      .then((count) => (count > 0 ? loadAccounts() : undefined))
      .catch(() => undefined);
  }
  // Which account owns a repository, and what it should commit as, may have changed.
  void refreshIdentityEverywhere();
}

export async function connectAccount(
  provider: ProviderId,
  host: string | null,
  username: string | null,
  token: string,
): Promise<Account> {
  const account = await addAccount(provider, host, username, token);
  await loadAccounts();
  return account;
}

/** Waits for the user to authorize a started sign-in, then refreshes the account list. */
export async function finishOAuth(sessionId: string): Promise<Account> {
  const account = await oauthComplete(sessionId);
  await loadAccounts();
  return account;
}

export async function disconnectAccount(id: string): Promise<void> {
  await removeAccount(id);
  await loadAccounts();
}

export async function makeDefault(id: string): Promise<void> {
  await setDefaultAccount(id);
  await loadAccounts();
}

export async function toggleUseForGit(id: string, value: boolean): Promise<void> {
  await setUseForGit(id, value);
  await loadAccounts();
}

/** Saves the commit identity of an account and rechecks the open repositories against it. */
export async function saveAccountIdentity(
  id: string,
  identity: AccountIdentity | null,
): Promise<void> {
  await setAccountIdentity(id, identity);
  await loadAccounts();
}
