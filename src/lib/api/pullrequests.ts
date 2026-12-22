import { invoke } from "@tauri-apps/api/core";
import type { ProviderId } from "#lib/api/integrations.ts";

/** Hosting repository of an open repository. */
export interface HostingInfo {
  provider: ProviderId;
  host: string;
  /** `owner/repo` (with subgroups for GitLab). */
  path: string;
  owner: string;
  name: string;
  webUrl: string;
  /** Git remote the repository was found through. */
  remote: string;
  /** Account used for API calls; `null` when none is connected for the host. */
  accountId: string | null;
}

export type PrState = "open" | "closed" | "merged";
export type PrFilter = PrState | "all";

export interface PrUser {
  username: string;
  displayName: string;
  avatarUrl: string | null;
}

export interface PullRequest {
  number: number;
  title: string;
  /** Markdown as written on the provider, shown as plain text. */
  body: string | null;
  state: PrState;
  draft: boolean;
  author: PrUser | null;
  sourceBranch: string;
  targetBranch: string;
  sourceRepo: string | null;
  /** The source branch lives in the target repository (not a fork). */
  sameRepo: boolean;
  sourceCloneUrl: string | null;
  createdAt: string | null;
  updatedAt: string | null;
  webUrl: string;
}

export interface NewPullRequest {
  source: string;
  target: string;
  title: string;
  body: string;
  draft: boolean;
}

export const repoHostingInfo = (repoPath: string) =>
  invoke<HostingInfo | null>("repo_hosting_info", { repoPath });

export const listPullRequests = (repoPath: string, state: PrFilter = "open") =>
  invoke<PullRequest[]>("list_pull_requests", { repoPath, state });

export const createPullRequest = (repoPath: string, pr: NewPullRequest) =>
  invoke<PullRequest>("create_pull_request", {
    repoPath,
    source: pr.source,
    target: pr.target,
    title: pr.title,
    body: pr.body,
    draft: pr.draft,
  });

/** Default branch of the hosting repository, `null` when unknown. */
export const hostingDefaultBranch = (repoPath: string) =>
  invoke<string | null>("hosting_default_branch", { repoPath });

/** Fetches the head of the pull request into a local branch and switches to it. */
export const checkoutPullRequest = (repoPath: string, number: number) =>
  invoke<string>("checkout_pull_request", { repoPath, number });
