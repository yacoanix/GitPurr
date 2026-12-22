import type { NetworkOp, ProgressEvent, ProgressPhase } from "#lib/api/remote.ts";

/** Share of the whole bar each git phase covers (they run roughly in this order). */
const RANGES: Record<ProgressPhase, [number, number]> = {
  enumerating: [0, 5],
  counting: [0, 15],
  compressing: [15, 25],
  receiving: [25, 80],
  writing: [25, 90],
  resolving: [80, 98],
  checking: [90, 100],
  updating: [90, 100],
};

/** Maps the percentage of one phase to the percentage of the whole operation. */
export function overallPercent(phase: ProgressPhase, percent: number): number {
  const [from, to] = RANGES[phase] ?? [0, 100];
  const clamped = Math.min(100, Math.max(0, percent));
  return Math.round(from + ((to - from) * clamped) / 100);
}

export interface NetProgress {
  op: NetworkOp;
  phase: ProgressPhase | null;
  /** 0..100 over the whole operation; never goes back. */
  percent: number;
  /** Git finished; the app is reloading graph, refs and status. */
  refreshing: boolean;
}

interface ProgressState {
  byPath: Record<string, NetProgress | undefined>;
}

export const progressState: ProgressState = $state({ byPath: {} });

/** Marks a network operation as started (indeterminate until the first event). */
export function beginProgress(path: string, op: NetworkOp): void {
  progressState.byPath[path] = { op, phase: null, percent: 0, refreshing: false };
}

/** Applies a backend progress event; events for operations that are not running are dropped. */
export function applyProgress(event: ProgressEvent): void {
  const current = progressState.byPath[event.path];
  if (!current || current.op !== event.op) return;
  current.phase = event.phase;
  current.percent = Math.max(current.percent, overallPercent(event.phase, event.percent));
}

/** The network phase is over: the bar turns indeterminate while the app reloads its data. */
export function markRefreshing(path: string): void {
  const current = progressState.byPath[path];
  if (current) current.refreshing = true;
}

export function endProgress(path: string): void {
  delete progressState.byPath[path];
}

export function progressFor(path: string): NetProgress | null {
  return progressState.byPath[path] ?? null;
}

/** Test helper. */
export function resetProgress(): void {
  progressState.byPath = {};
}
