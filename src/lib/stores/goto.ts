import { resolveCommit } from "#lib/api/graph.ts";
import { errorMessage } from "#lib/api/repo.ts";
import { t } from "#lib/i18n/index.ts";
import { getDetail } from "#lib/stores/detail.svelte.ts";
import { getHistory } from "#lib/stores/history.svelte.ts";
import { askPrompt } from "#lib/stores/dialogs.svelte.ts";
import { getGraph } from "#lib/stores/graph.svelte.ts";
import { warn } from "#lib/stores/ops.svelte.ts";

/** `hidden`: the commit exists but the active filters leave it out of the graph. */
export type GoToResult = "found" | "not-found" | "hidden";

/** Selects and scrolls to the commit a sha prefix, branch or tag points to. */
export async function goToCommit(path: string, query: string): Promise<GoToResult> {
  const sha = await resolveCommit(path, query);
  if (!sha) return "not-found";
  return (await getGraph(path).selectSha(sha, "center")) ? "found" : "hidden";
}

/** Selects and scrolls to the HEAD commit. */
export async function goToHead(path: string): Promise<GoToResult> {
  const sha = getGraph(path).meta?.headSha ?? null;
  if (!sha) return "not-found";
  return (await getGraph(path).selectSha(sha, "center")) ? "found" : "hidden";
}

function report(result: GoToResult): void {
  if (result === "not-found") warn(t("goto.notFound"));
  else if (result === "hidden") warn(t("goto.hidden"));
}

export async function runGoToHead(path: string): Promise<void> {
  try {
    report(await goToHead(path));
  } catch (e) {
    warn(errorMessage(e));
  }
}

/** Shows a tag's details and scrolls the graph to its commit. */
export async function revealTag(path: string, name: string, sha: string): Promise<void> {
  // The file history covers the graph.
  getHistory(path).close();
  void getDetail(path).showTag(name, sha);
  try {
    report((await getGraph(path).selectSha(sha, "center")) ? "found" : "hidden");
  } catch (e) {
    warn(errorMessage(e));
  }
}

/** Asks for a sha prefix, branch or tag and jumps to it. */
export async function promptGoTo(path: string): Promise<void> {
  const answer = await askPrompt({
    title: t("goto.title"),
    label: t("goto.label"),
    hint: t("goto.hint"),
    placeholder: t("goto.placeholder"),
    confirmLabel: t("goto.confirm"),
    validate: async (value) =>
      (await resolveCommit(path, value)) === null ? t("goto.notFound") : null,
  });
  if (!answer) return;
  try {
    report(await goToCommit(path, answer.value));
  } catch (e) {
    warn(errorMessage(e));
  }
}
