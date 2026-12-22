import { cloneRepository, onCloneProgress, type CloneOptions } from "#lib/api/clone.ts";
import type { ProgressPhase } from "#lib/api/remote.ts";
import { overallPercent } from "#lib/stores/progress.svelte.ts";

let counter = 0;

/** Unique id of a clone job (the backend uses it to route progress and cancellation). */
export function newCloneId(): string {
  counter += 1;
  return `clone-${Date.now()}-${counter}`;
}

/** Progress of a running clone: the git phase and the percentage of the whole operation. */
export type CloneProgress = (phase: ProgressPhase, percent: number) => void;

/**
 * Clones with progress reporting; resolves with the path of the new working directory. The
 * percentage never goes back. Cancel through `cancelClone(id)`.
 */
export async function runClone(
  id: string,
  options: CloneOptions,
  onProgress: CloneProgress,
): Promise<string> {
  let best = 0;
  const unlisten = await onCloneProgress((e) => {
    if (e.id !== id) return;
    best = Math.max(best, overallPercent(e.phase, e.percent));
    onProgress(e.phase, best);
  }).catch(() => undefined);
  try {
    return await cloneRepository(id, options);
  } finally {
    unlisten?.();
  }
}
