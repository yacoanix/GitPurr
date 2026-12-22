import type { Account, ProviderId } from "#lib/api/integrations.ts";
import type { MessageKey } from "#lib/i18n/index.ts";

export const PROVIDERS: readonly ProviderId[] = ["github", "gitlab", "bitbucket"];

export const DEFAULT_HOSTS: Record<ProviderId, string> = {
  github: "github.com",
  gitlab: "gitlab.com",
  bitbucket: "bitbucket.org",
};

/** Bitbucket Cloud has a single host; the others accept GitHub Enterprise / self-managed ones. */
export function hostEditable(provider: ProviderId): boolean {
  return provider !== "bitbucket";
}

/** Bitbucket authenticates with the Atlassian e-mail next to the API token. */
export function needsUsername(provider: ProviderId): boolean {
  return provider === "bitbucket";
}

/** Permissions the token should have, shown next to the token field. */
export const REQUIRED_SCOPES: Record<ProviderId, string> = {
  github: "repo, read:user, read:org, user:email (optional, for commit e-mails)",
  gitlab: "api, read_user, read_repository, write_repository",
  bitbucket:
    "read:user:bitbucket, read:workspace:bitbucket, read:repository:bitbucket, write:repository:bitbucket, read:pullrequest:bitbucket, write:pullrequest:bitbucket, admin:repository:bitbucket",
};

/** Permissions a token needs to create repositories. */
export const CREATE_SCOPES: Record<ProviderId, string> = {
  github: "repo (classic) or Administration: write (fine-grained), read:org for organizations",
  gitlab: "api",
  bitbucket: "admin:repository:bitbucket, write:repository:bitbucket",
};

export interface ConnectForm {
  provider: ProviderId;
  host: string;
  username: string;
  token: string;
}

/** True when the connect form has everything the backend needs to validate the token. */
export function connectReady(form: ConnectForm): boolean {
  if (form.token.trim() === "") return false;
  if (needsUsername(form.provider) && form.username.trim() === "") return false;
  if (hostEditable(form.provider) && /\s/.test(form.host.trim())) return false;
  return true;
}

/** Accounts of one provider, defaults first, then by host and name. */
export function accountsOf(accounts: readonly Account[], provider: ProviderId): Account[] {
  return accounts
    .filter((a) => a.provider === provider)
    .sort(
      (a, b) =>
        a.host.localeCompare(b.host) ||
        Number(b.isDefault) - Number(a.isDefault) ||
        a.username.localeCompare(b.username),
    );
}

const ERROR_KEYS: Record<string, MessageKey> = {
  invalidToken: "integrations.error.invalidToken",
  insufficientScopes: "integrations.error.scopes",
  hostUnreachable: "integrations.error.host",
  network: "integrations.error.network",
  secretStorage: "integrations.error.keychain",
  oauthExpired: "integrations.oauth.error.expired",
  oauthDenied: "integrations.oauth.error.denied",
  oauthUnavailable: "integrations.oauth.error.unavailable",
  oauthReauth: "integrations.oauth.error.reauth",
  oauthPortInUse: "integrations.oauth.error.portInUse",
};

/** i18n key for a failed integrations call, or `null` when the raw message should be shown. */
export function integrationErrorKey(kind: string | null): MessageKey | null {
  return kind ? (ERROR_KEYS[kind] ?? null) : null;
}

/** Page where the user can revoke GitPurr's access after removing an OAuth account. */
export const REVOKE_URLS: Partial<Record<ProviderId, string>> = {
  github: "https://github.com/settings/applications",
  gitlab: "https://gitlab.com/-/user_settings/applications",
  bitbucket: "https://bitbucket.org/account/settings/app-authorizations/",
};

/** Whether the host input is the public host of a provider that supports signing in. */
export function signInHostOffered(provider: ProviderId, host: string): boolean {
  const h = host.trim().toLowerCase();
  return (
    (provider === "github" && ["", "github.com"].includes(h)) ||
    (provider === "gitlab" && ["", "gitlab.com"].includes(h)) ||
    (provider === "bitbucket" && ["", "bitbucket.org"].includes(h))
  );
}

/** `m:ss` of a number of seconds, never negative. */
export function formatCountdown(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const s = total % 60;
  return `${Math.floor(total / 60)}:${s.toString().padStart(2, "0")}`;
}

/** Seconds left until `deadlineMs`, as of `nowMs`. */
export function secondsLeft(deadlineMs: number, nowMs: number): number {
  return Math.max(0, Math.ceil((deadlineMs - nowMs) / 1000));
}

export type CloneProtocol = "https" | "ssh";

/** Clone URL of `repo` for the chosen protocol; SSH falls back to HTTPS when it has none. */
export function repoCloneUrl(
  repo: { cloneHttps: string; cloneSsh: string | null },
  protocol: CloneProtocol,
): string {
  return protocol === "ssh" && repo.cloneSsh ? repo.cloneSsh : repo.cloneHttps;
}

/** Delay between the last keystroke and the repository search. */
export const REPO_SEARCH_DELAY_MS = 300;

/** Short label of the clone source: `@user · host`. */
export function accountOptionLabel(account: Account): string {
  return `${account.displayName} (@${account.username}) · ${account.host}`;
}

/** Page of an unfinished repository list after receiving `next`, without duplicates. */
export function mergeRepos<T extends { fullName: string }>(current: T[], next: T[]): T[] {
  const seen = new Set(current.map((r) => r.fullName));
  return [...current, ...next.filter((r) => !seen.has(r.fullName))];
}
