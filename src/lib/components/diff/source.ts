import type { FileChange, FileDiff } from "$lib/api/diff";

/**
 * A diff supplied by the caller (file history) instead of the commit / working tree
 * stores. Reads must be reactive: implement it with getters over `$state` fields.
 */
export interface DiffSource {
  readonly diff: FileDiff | null;
  readonly change: FileChange | null;
  readonly loading: boolean;
  readonly error: string | null;
  /** Changes when another file or commit is shown (resets scroll position). */
  readonly key: string;
  /** Reloads the diff after a display option changed. */
  reload(): void;
}
