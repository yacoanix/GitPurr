import type { BranchToDelete, CleanupCandidate, DeleteResult } from "#lib/api/ops.ts";

export type SelectAllState = "none" | "some" | "all";

/** Merged branches are safe to delete; anything with commits outside the base needs a tick. */
export function defaultSelection(candidates: CleanupCandidate[]): Set<string> {
  return new Set(candidates.filter((c) => c.status === "merged").map((c) => c.name));
}

export function selectAllState(
  candidates: CleanupCandidate[],
  selected: ReadonlySet<string>,
): SelectAllState {
  const n = candidates.filter((c) => selected.has(c.name)).length;
  if (n === 0) return "none";
  return n === candidates.length ? "all" : "some";
}

/** Clears the selection when everything is ticked, otherwise ticks everything. */
export function toggleAll(
  candidates: CleanupCandidate[],
  selected: ReadonlySet<string>,
): Set<string> {
  if (selectAllState(candidates, selected) === "all") return new Set();
  return new Set(candidates.map((c) => c.name));
}

export function toggleOne(selected: ReadonlySet<string>, name: string): Set<string> {
  const next = new Set(selected);
  if (!next.delete(name)) next.add(name);
  return next;
}

/** Selected branches whose commits may exist nowhere else. */
export function unmergedSelected(
  candidates: CleanupCandidate[],
  selected: ReadonlySet<string>,
): CleanupCandidate[] {
  return candidates.filter((c) => c.status !== "merged" && selected.has(c.name));
}

/** What to send to the backend: only the unmerged ones are forced. */
export function deletionRequest(
  candidates: CleanupCandidate[],
  selected: ReadonlySet<string>,
): BranchToDelete[] {
  return candidates
    .filter((c) => selected.has(c.name))
    .map((c) => ({ name: c.name, sha: c.sha, force: c.status !== "merged" }));
}

export function splitResults(results: DeleteResult[]): {
  deleted: DeleteResult[];
  failed: DeleteResult[];
} {
  return {
    deleted: results.filter((r) => r.failure === null),
    failed: results.filter((r) => r.failure !== null),
  };
}

/** One "name sha" line per branch, for the clipboard. */
export function recoveryText(deleted: DeleteResult[]): string {
  return deleted.map((r) => `${r.name} ${r.sha}`).join("\n");
}
