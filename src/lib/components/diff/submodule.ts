import type { SubmoduleChange } from "#lib/api/diff.ts";

/** First 7 characters of a commit id; `∅` when the side has none (added / removed submodule). */
export function shortSha(sha: string | null): string {
  return sha ? sha.slice(0, 7) : "∅";
}

/** `abc1234..def5678`: the commit range a submodule pointer moved over. */
export function rangeLabel(change: SubmoduleChange): string {
  return `${shortSha(change.oldSha)}..${shortSha(change.newSha)}`;
}
