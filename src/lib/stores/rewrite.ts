import { errorMessage } from "#lib/api/repo.ts";
import {
  getRebasePlan,
  getRewriteScope,
  type QuickAction,
  type RewriteScope,
} from "#lib/api/ops.ts";
import { t } from "#lib/i18n/index.ts";
import { askConfirm, askPrompt } from "#lib/stores/dialogs.svelte.ts";
import { getRepoOps, warn } from "#lib/stores/ops.svelte.ts";
import { prefs } from "#lib/stores/prefs.svelte.ts";
import {
  closeRebaseEditor,
  showRebaseEditor,
  type RebaseEditor,
} from "#lib/stores/rebase.svelte.ts";

/** Splits a commit message into its summary line and the rest. */
export function splitMessage(message: string): { summary: string; body: string } {
  const text = message.replace(/\r\n/g, "\n").trim();
  const nl = text.indexOf("\n");
  if (nl === -1) return { summary: text, body: "" };
  return { summary: text.slice(0, nl).trim(), body: text.slice(nl + 1).trim() };
}

/** Joins the summary and body fields of the reword dialog. */
export function joinMessage(summary: string, body: string): string {
  const head = summary.trim();
  const rest = body.trim();
  return rest ? `${head}\n\n${rest}` : head;
}

/** Looks up what a rewrite of `sha` touches; warns and returns `null` when it is not possible. */
async function scopeOf(path: string, sha: string): Promise<RewriteScope | null> {
  try {
    const scope = await getRewriteScope(path, sha);
    if (!scope.onBranch) {
      warn(t("rewrite.notOnBranch"));
      return null;
    }
    return scope;
  } catch (e) {
    warn(errorMessage(e));
    return null;
  }
}

/** Confirms rewriting commits that are already on the upstream branch. */
export function confirmRewritePushed(upstream: string | null): Promise<boolean> {
  return askConfirm({
    title: t("rewrite.pushed.title"),
    message: t("rewrite.pushed.message", { upstream: upstream ?? t("rewrite.pushed.remote") }),
    confirmLabel: t("rewrite.pushed.confirm"),
    danger: true,
  });
}

/** Opens the interactive rebase editor for the commits after `sha`. */
export async function openRebaseEditor(path: string, sha: string): Promise<void> {
  const scope = await scopeOf(path, sha);
  if (!scope) return;
  if (scope.isHead) {
    warn(t("rebase.nothingAfter"));
    return;
  }
  try {
    const plan = await getRebasePlan(path, sha);
    if (plan.hasMerges) {
      warn(t("rebase.hasMerges"));
      return;
    }
    showRebaseEditor(path, plan);
  } catch (e) {
    warn(errorMessage(e));
  }
}

/** Start button of the editor: confirms, runs the rebase and closes the editor on success. */
export async function startRebase(path: string, editor: RebaseEditor): Promise<void> {
  if (!editor.valid) return;
  if (editor.rewritesPushed && !(await confirmRewritePushed(editor.plan.upstream))) return;
  const autostash = editor.plan.dirty && editor.autostash;
  const outcome = await getRepoOps(path).rebaseInteractive(
    editor.plan.base,
    editor.toEntries(),
    autostash,
  );
  if (outcome.ok) closeRebaseEditor();
}

/** Context menu quick action on a single commit of the current branch. */
export async function runQuickRewrite(
  path: string,
  sha: string,
  action: QuickAction,
): Promise<void> {
  const scope = await scopeOf(path, sha);
  if (!scope) return;
  if (scope.isMerge) {
    warn(t("rewrite.isMerge"));
    return;
  }
  if ((action === "squash-into-parent" || action === "move-down") && !scope.hasParent) {
    warn(t("rewrite.noParent"));
    return;
  }
  if (action === "move-up" && scope.isHead) {
    warn(t("rewrite.alreadyNewest"));
    return;
  }
  let message: string | null = null;
  if (action === "reword") {
    const { summary, body } = splitMessage(scope.message);
    const result = await askPrompt({
      title: t("rewrite.reword.title"),
      label: t("rewrite.reword.summary"),
      confirmLabel: t("rewrite.reword.confirm"),
      initial: summary,
      secondaryLabel: t("rewrite.reword.body"),
      secondaryInitial: body,
    });
    if (!result) return;
    message = joinMessage(result.value, result.secondary);
    if (message === scope.message.trim()) return;
  }
  if (action === "drop" && prefs.confirmDestructive) {
    const ok = await askConfirm({
      title: t("rewrite.drop.title"),
      message: t("rewrite.drop.message", { sha: sha.slice(0, 7) }),
      confirmLabel: t("rewrite.drop.confirm"),
      danger: true,
    });
    if (!ok) return;
  }
  const earliestPushed =
    action === "squash-into-parent" || action === "move-down" ? scope.parentPushed : scope.pushed;
  if (earliestPushed && !(await confirmRewritePushed(null))) return;
  // Amending the tip leaves the rest of the working tree alone; everything else rebases.
  const needsStash = scope.dirty && !(action === "reword" && scope.isHead);
  if (needsStash) {
    const ok = await askConfirm({
      title: t("rewrite.autostash.title"),
      message: t("rewrite.autostash.message"),
      confirmLabel: t("rewrite.autostash.confirm"),
    });
    if (!ok) return;
  }
  await getRepoOps(path).quickRewrite(sha, action, message, needsStash);
}
