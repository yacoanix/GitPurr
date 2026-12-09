import { invoke } from "@tauri-apps/api/core";

export type ProviderId = "github" | "gitlab" | "bitbucket";

export interface Account {
  id: string;
  provider: ProviderId;
  host: string;
  username: string;
  displayName: string;
  avatarUrl: string | null;
  /** Unix timestamp in seconds. */
  createdAt: number;
  useForGit: boolean;
  /** Default account of its provider and host. */
  isDefault: boolean;
}

export interface RepoSummary {
  name: string;
  fullName: string;
  owner: string;
  description: string | null;
  private: boolean;
  cloneHttps: string;
  cloneSsh: string | null;
  defaultBranch: string | null;
  updatedAt: string | null;
  webUrl: string;
}

export interface RepoPage {
  repos: RepoSummary[];
  page: number;
  hasMore: boolean;
}

export const listAccounts = () => invoke<Account[]>("list_accounts");

/** Validates the token with the provider and saves the account. */
export const addAccount = (
  provider: ProviderId,
  host: string | null,
  username: string | null,
  token: string,
) => invoke<Account>("add_account", { provider, host, username, token });

export const removeAccount = (id: string) => invoke<void>("remove_account", { id });

export const setDefaultAccount = (id: string) => invoke<void>("set_default_account", { id });

export const setUseForGit = (id: string, value: boolean) =>
  invoke<void>("set_use_for_git", { id, value });

export const listAccountRepos = (accountId: string, query: string | null, page: number | null) =>
  invoke<RepoPage>("list_account_repos", { accountId, query, page });

/** Provider page where a token is created, with the recommended scopes prefilled. */
export const accountTokenUrl = (provider: ProviderId, host: string | null) =>
  invoke<string>("account_token_url", { provider, host });
