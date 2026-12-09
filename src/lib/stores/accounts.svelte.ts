import {
  addAccount,
  listAccounts,
  removeAccount,
  setDefaultAccount,
  setUseForGit,
  type Account,
  type ProviderId,
} from "$lib/api/integrations";

interface AccountsState {
  list: Account[];
  loaded: boolean;
}

/** Connected accounts, shared by the settings section and the clone dialog. */
export const accounts: AccountsState = $state({ list: [], loaded: false });

export async function loadAccounts(): Promise<void> {
  accounts.list = await listAccounts();
  accounts.loaded = true;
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
