import { invoke } from "@tauri-apps/api/core";
import type { AccountIdentity } from "#lib/api/integrations.ts";
import type { CommitIdentity } from "#lib/api/status.ts";
import type { Identity } from "#lib/api/system.ts";

/** An account a repository could belong to. */
export interface AccountCandidate {
  accountId: string;
  username: string;
  /** `@login · host`. */
  label: string;
  identity: AccountIdentity | null;
}

/** What a repository should commit as (per its hosting account) against what git will use. */
export interface RepoIdentityStatus {
  accountId: string | null;
  /** `@login · host`. */
  accountLabel: string | null;
  expected: AccountIdentity | null;
  /** Identity git resolves for the next commit. */
  effective: CommitIdentity;
  /** The repository's own `user.*` values. */
  local: Identity;
  /** No expectation, or the e-mails agree (always true while ambiguous). */
  matches: boolean;
  /** Several accounts share the host and nothing says which one owns the repository. */
  ambiguous: boolean;
  /** The account the repository is bound to, if any. */
  bound: string | null;
  /** Every account on the repository's host. */
  candidates: AccountCandidate[];
}

export const repoIdentityStatus = (path: string) =>
  invoke<RepoIdentityStatus>("repo_identity_status", { path });

/** Binds the repository to an account (`null`: choose automatically again). */
export const setRepoAccount = (path: string, accountId: string | null) =>
  invoke<void>("set_repo_account", { path, accountId });
