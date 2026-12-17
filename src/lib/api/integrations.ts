import { invoke } from "@tauri-apps/api/core";

export type ProviderId = "github" | "gitlab" | "bitbucket";

/** How an account was connected: a pasted token or the provider's sign-in (OAuth). */
export type AuthKind = "token" | "oauth";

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
  authKind: AuthKind;
  /** The OAuth session cannot be refreshed: the user has to sign in again. */
  needsReauth: boolean;
  /** Name and e-mail commits to this account's repositories should use. */
  commitIdentity?: AccountIdentity;
}

export interface AccountIdentity {
  name: string;
  email: string;
}

/** An e-mail address an account could sign commits with. */
export interface AccountEmail {
  email: string;
  primary: boolean;
  verified: boolean;
  /** The provider's privacy address (`...@users.noreply.<host>`). */
  noreply: boolean;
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
  fork: boolean;
  archived: boolean;
  language: string | null;
  stars: number | null;
  topics: string[];
}

export type NamespaceKind = "organization" | "group" | "workspace";

/** An organization, group or workspace of an account. */
export interface Namespace {
  /** Provider id (numeric for GitLab groups, the slug elsewhere). */
  id: string;
  slug: string;
  name: string;
  avatarUrl: string | null;
  kind: NamespaceKind;
}

export type RepoScope =
  { kind: "all" } | { kind: "mine" } | { kind: "starred" } | { kind: "namespace"; slug: string };

export type RepoSort = "updated" | "name";

export interface NewRemoteRepo {
  name: string;
  description: string | null;
  private: boolean;
  initReadme: boolean;
  /** `null` creates the repository in the user's own space. */
  namespace: { id: string; slug: string } | null;
  /** Bitbucket project key. */
  projectKey: string | null;
}

/** A local repository and the `host/path` keys of its remotes. */
export interface LocalClone {
  path: string;
  keys: string[];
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

export const listAccountRepos = (
  accountId: string,
  query: string | null,
  page: number | null,
  scope: RepoScope | null = null,
  sort: RepoSort | null = null,
) => invoke<RepoPage>("list_account_repos", { accountId, query, page, scope, sort });

export const listAccountNamespaces = (accountId: string) =>
  invoke<Namespace[]>("list_account_namespaces", { accountId });

/** Creates a repository on the provider of the account. */
export const createAccountRepo = (accountId: string, repo: NewRemoteRepo) =>
  invoke<RepoSummary>("create_account_repo", { accountId, new: repo });

/** Local repositories (recents and the ones in `folder`) with the keys of their remotes. */
export const listLocalClones = (folder: string | null) =>
  invoke<LocalClone[]>("list_local_clones", { folder });

/** `~/Projects` of the current user. */
export const defaultCloneFolder = () => invoke<string>("default_clone_folder");

/** Creates the folder (and parents) when missing. */
export const ensureDirectory = (path: string) => invoke<string>("ensure_directory", { path });

/** Provider page where a token is created, with the recommended scopes prefilled. */
export const accountTokenUrl = (provider: ProviderId, host: string | null) =>
  invoke<string>("account_token_url", { provider, host });

/** What the user needs to authorize a sign-in on the provider page. */
export interface DeviceCodeInfo {
  /** Identifies the sign-in in `oauthComplete` and `oauthCancel`. */
  sessionId: string;
  /** `device`: type `userCode` on the page; `authCode`: authorize in the browser, no code. */
  flow: "device" | "authCode";
  /** Empty in the `authCode` flow. */
  userCode: string;
  verificationUri: string;
  /** Seconds the code stays valid. */
  expiresIn: number;
  /** Seconds between provider polls. */
  interval: number;
}

/** Whether "Sign in with <provider>" works for the host (a client id is configured). */
export const oauthAvailable = (provider: ProviderId, host: string | null) =>
  invoke<boolean>("oauth_available", { provider, host });

/** Starts a sign-in: a device code to show, or the browser page of the loopback flow. */
export const oauthStart = (provider: ProviderId, host: string | null) =>
  invoke<DeviceCodeInfo>("oauth_start", { provider, host });

/** Resolves once the user authorizes the sign-in and the account is saved. */
export const oauthComplete = (sessionId: string) =>
  invoke<Account>("oauth_complete", { sessionId });

/** Stops a sign-in; the pending `oauthComplete` fails with a `cancelled` error. */
export const oauthCancel = (sessionId: string) => invoke<boolean>("oauth_cancel", { sessionId });

/** E-mail addresses of the account, best first (what the token may read). */
export const accountEmails = (accountId: string) =>
  invoke<AccountEmail[]>("account_emails", { accountId });

/** Saves the commit identity of an account; `null` clears it. */
export const setAccountIdentity = (accountId: string, identity: AccountIdentity | null) =>
  invoke<void>("set_account_identity", { accountId, identity });

/** Gives the accounts without a commit identity their default one; returns how many. */
export const fillMissingIdentities = () => invoke<number>("fill_missing_identities");
