import { getDetail } from "#lib/stores/detail.svelte.ts";
import { getGraph } from "#lib/stores/graph.svelte.ts";

/**
 * Shows the changes between `base` and `target` in the detail panel. The graph selection
 * stays (or goes back) on `base`, so the panel header reads "base ↔ target".
 */
export async function compareWithSelected(
  path: string,
  base: string,
  target: string,
): Promise<void> {
  const graph = getGraph(path);
  if (graph.selectedSha !== base) await graph.selectSha(base, "none");
  await getDetail(path).startCompare(base, target);
}
