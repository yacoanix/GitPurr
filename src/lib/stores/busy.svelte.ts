/** Global registry of slow operations in flight, shown by the status bar. */

export interface BusyEntry {
  id: number;
  /** Repository the operation belongs to, `null` for app-wide work. */
  repo: string | null;
  /** Translated description, e.g. "Staging files…". */
  label: string;
  startedAt: number;
  /** Stops the operation when the backend supports it. */
  cancel?: () => void;
}

/** After this long the indicator says the operation is still running. */
export const LONG_BUSY_MS = 10_000;
/** Operations faster than this never flash an indicator. */
export const BUSY_SHOW_DELAY_MS = 250;

interface BusyState {
  entries: BusyEntry[];
}

export const busyState: BusyState = $state({ entries: [] });

let nextId = 1;

export interface BeginOptions {
  repo?: string | null;
  cancel?: () => void;
  /** Injected clock for tests. */
  now?: number;
}

/** Registers a running operation; call the returned function once it ends (idempotent). */
export function beginBusy(label: string, options: BeginOptions = {}): () => void {
  const entry: BusyEntry = {
    id: nextId++,
    repo: options.repo ?? null,
    label,
    startedAt: options.now ?? Date.now(),
    cancel: options.cancel,
  };
  busyState.entries.push(entry);
  return () => {
    const i = busyState.entries.findIndex((e) => e.id === entry.id);
    if (i >= 0) busyState.entries.splice(i, 1);
  };
}

/** Runs `fn` while it is registered as busy. */
export async function trackBusy<T>(
  label: string,
  fn: () => Promise<T>,
  options: BeginOptions = {},
): Promise<T> {
  const end = beginBusy(label, options);
  try {
    return await fn();
  } finally {
    end();
  }
}

export interface BusySummary {
  label: string;
  /** Number of operations in flight (including the shown one). */
  count: number;
  /** The shown operation has been running longer than {@link LONG_BUSY_MS}. */
  slow: boolean;
  startedAt: number;
  cancel?: () => void;
}

/**
 * What the indicator should show at time `now`: the oldest operation that has outlived the
 * show delay and belongs to `repo` (or to no repository). `null` when nothing is worth showing.
 */
export function summarizeBusy(
  entries: readonly BusyEntry[],
  now: number,
  repo: string | null,
): BusySummary | null {
  const relevant = entries.filter((e) => e.repo === null || e.repo === repo);
  const visible = relevant.filter((e) => now - e.startedAt >= BUSY_SHOW_DELAY_MS);
  if (visible.length === 0) return null;
  const first = visible.reduce((a, b) => (b.startedAt < a.startedAt ? b : a));
  return {
    label: first.label,
    count: visible.length,
    slow: now - first.startedAt >= LONG_BUSY_MS,
    startedAt: first.startedAt,
    cancel: first.cancel,
  };
}

/** Test helper. */
export function resetBusy(): void {
  busyState.entries.length = 0;
}
