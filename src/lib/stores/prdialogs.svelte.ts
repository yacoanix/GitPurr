import * as api from "#lib/api/pullrequests.ts";
import type { NewPullRequest, PullRequest } from "#lib/api/pullrequests.ts";
import { errorMessage } from "#lib/api/repo.ts";
import { openExternal } from "#lib/api/system.ts";
import { t } from "#lib/i18n/index.ts";
import { pushBranch } from "#lib/stores/network.svelte.ts";
import { getRepoOps, notify, warn } from "#lib/stores/ops.svelte.ts";
import { getPullRequests } from "#lib/stores/pullrequests.svelte.ts";
import { nounKey, prErrorKey } from "#lib/stores/pullrequests.ts";

interface PrUi {
  /** Pull request shown in the detail dialog. */
  detail: { path: string; pr: PullRequest } | null;
  /** The "create pull request" dialog; `source` is the branch to start from. */
  create: { path: string; source: string | null } | null;
}

export const prUi: PrUi = $state({ detail: null, create: null });

export function openPrDetail(path: string, pr: PullRequest): void {
  prUi.detail = { path, pr };
}

export function closePrDetail(): void {
  prUi.detail = null;
}

export function openCreatePr(path: string, source: string | null = null): void {
  prUi.create = { path, source };
}

export function closeCreatePr(): void {
  prUi.create = null;
}

export async function openInBrowser(url: string): Promise<void> {
  try {
    await openExternal(url);
  } catch (e) {
    warn(errorMessage(e));
  }
}

export async function copyLink(url: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(url);
    notify(t("menu.copied"));
  } catch {
    // Clipboard unavailable: nothing to do.
  }
}

/** Fetches the head of a pull request into a local branch and switches to it. */
export async function checkoutPr(path: string, pr: PullRequest): Promise<boolean> {
  const outcome = await getRepoOps(path).run(() => api.checkoutPullRequest(path, pr.number), {
    label: t("ops.label.checkout"),
    success: t("pr.checkedOut", { number: pr.number }),
    activity: "fetch",
    retry: () => void checkoutPr(path, pr),
  });
  if (outcome.ok) closePrDetail();
  return outcome.ok;
}

export interface CreateResult {
  ok: boolean;
  /** Backend error kind of a failure, `null` for a local problem. */
  kind: string | null;
  message: string;
}

/**
 * Creates the pull request, pushing the source branch first when asked to. On success a toast
 * links to it and the list of the repository is refreshed.
 */
export async function createPr(
  path: string,
  form: NewPullRequest,
  pushFirst: boolean,
  remote: string | null = null,
): Promise<CreateResult> {
  if (pushFirst) {
    const pushed = await pushBranch(path, { branch: form.source, remote, setUpstream: true });
    if (!pushed.ok) {
      return { ok: false, kind: pushed.error?.kind ?? null, message: pushed.error?.message ?? "" };
    }
  }
  try {
    const created = await api.createPullRequest(path, form);
    const store = getPullRequests(path);
    const noun = store.hosting ? t(nounKey(store.hosting.provider)) : t("pr.noun.pull");
    notify(t("pr.created", { noun, number: created.number }), {
      label: t("pr.open"),
      run: () => void openInBrowser(created.webUrl),
    });
    void store.refresh();
    return { ok: true, kind: null, message: "" };
  } catch (e) {
    const kind =
      e && typeof e === "object" && "kind" in e ? String((e as { kind: unknown }).kind) : null;
    const key = prErrorKey(kind);
    return { ok: false, kind, message: key ? t(key) : errorMessage(e) };
  }
}
