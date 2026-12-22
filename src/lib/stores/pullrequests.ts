import type { HostingInfo, PullRequest } from "#lib/api/pullrequests.ts";
import type { ProviderId } from "#lib/api/integrations.ts";
import type { MessageKey } from "#lib/i18n/index.ts";

/** GitLab calls them merge requests; the other providers pull requests. */
export function nounKey(provider: ProviderId): MessageKey {
  return provider === "gitlab" ? "pr.noun.merge" : "pr.noun.pull";
}

/** Title of the sidebar section. */
export function sectionKey(provider: ProviderId): MessageKey {
  return provider === "gitlab" ? "pr.section.merge" : "pr.section.pull";
}

/** Short branch name of `ref`: `origin/feat/x` -> `feat/x` when `ref` is on `remote`. */
export function branchOnRemote(ref: string, remote: string): string | null {
  const prefix = `${remote}/`;
  return ref.startsWith(prefix) && ref.length > prefix.length ? ref.slice(prefix.length) : null;
}

/** Open pull requests by the source branch they come from; forks are left out. */
export function bySourceBranch(prs: readonly PullRequest[]): Map<string, PullRequest> {
  const map = new Map<string, PullRequest>();
  for (const pr of prs) {
    if (pr.state === "open" && pr.sameRepo && !map.has(pr.sourceBranch)) {
      map.set(pr.sourceBranch, pr);
    }
  }
  return map;
}

/** Pull request of a ref pill: by its local branch name, or its branch on the hosting remote. */
export function prForRef(
  map: ReadonlyMap<string, PullRequest>,
  hosting: Pick<HostingInfo, "remote"> | null,
  ref: { localName: string | null; remoteRef: string | null },
): PullRequest | null {
  if (ref.localName) return map.get(ref.localName) ?? null;
  if (ref.remoteRef && hosting) {
    const name = branchOnRemote(ref.remoteRef, hosting.remote);
    if (name) return map.get(name) ?? null;
  }
  return null;
}

/** Only branches already tracking a branch of the hosting remote can open a pull request. */
export function canCreateFor(hosting: Pick<HostingInfo, "remote"> | null, upstream: string | null) {
  return !!hosting && !!upstream && branchOnRemote(upstream, hosting.remote) !== null;
}

/** Whether `branch` is on the hosting remote with nothing left to push. */
export function isPushed(
  hosting: Pick<HostingInfo, "remote"> | null,
  branch: { upstream: string | null; ahead: number } | undefined,
): boolean {
  return !!branch && canCreateFor(hosting, branch.upstream) && branch.ahead === 0;
}

/** Target branches to offer: branches of the hosting remote other than the source. */
export function targetOptions(
  remotes: readonly { remote: string; name: string }[],
  hostingRemote: string,
  source: string,
): string[] {
  return remotes
    .filter((r) => r.remote === hostingRemote && r.name !== "HEAD" && r.name !== source)
    .map((r) => r.name);
}

/** Default target: the provider default branch when it exists, else main / master / first. */
export function pickTarget(options: readonly string[], providerDefault: string | null): string {
  for (const candidate of [providerDefault, "main", "master", "develop"]) {
    if (candidate && options.includes(candidate)) return candidate;
  }
  return options[0] ?? providerDefault ?? "";
}

/** Whether the create form can be sent. */
export function createReady(form: {
  source: string;
  target: string;
  title: string;
  busy: boolean;
}): boolean {
  return (
    !form.busy &&
    form.title.trim() !== "" &&
    form.source !== "" &&
    form.target !== "" &&
    form.source !== form.target
  );
}

/** Title of a new pull request from the last commit summary, or a readable branch name. */
export function suggestTitle(summary: string | null, branch: string): string {
  const text = summary?.trim();
  if (text) return text;
  const last = branch.split("/").pop() ?? branch;
  const words = last.replace(/[-_]+/g, " ").trim();
  return words ? words.charAt(0).toUpperCase() + words.slice(1) : branch;
}

export type PrListStatus = "idle" | "loading" | "ready" | "none" | "noAccount" | "error";

/** Status after the listing failed, from the backend error kind. */
export function statusForError(kind: string | null): PrListStatus {
  if (kind === "noAccount") return "noAccount";
  return "error";
}

const ERROR_KEYS: Record<string, MessageKey> = {
  noAccount: "pr.error.noAccount",
  notFound: "pr.error.notFound",
  insufficientScopes: "pr.error.forbidden",
  invalidToken: "pr.error.token",
  hostUnreachable: "pr.error.host",
  rateLimited: "pr.error.rateLimited",
};

/** i18n key for a failed pull request call, `null` when the raw message should be shown. */
export function prErrorKey(kind: string | null): MessageKey | null {
  return kind ? (ERROR_KEYS[kind] ?? null) : null;
}

/** Unix seconds of an ISO timestamp from a provider, `null` when missing or malformed. */
export function isoToUnix(iso: string | null): number | null {
  const ms = iso ? Date.parse(iso) : NaN;
  return Number.isNaN(ms) ? null : Math.floor(ms / 1000);
}
