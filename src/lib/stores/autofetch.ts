/** Minutes of window inactivity after which auto-fetch pauses. */
export const FOCUS_GRACE_MS = 30 * 60_000;
/** How often the scheduler checks whether a fetch is due. */
export const TICK_MS = 30_000;
/** Consecutive failures that trigger the (single) warning. */
export const FAILURES_BEFORE_WARNING = 3;

export interface AutoFetchDeps {
  /** Repository of the active tab. */
  activePath: () => string | null;
  /** Interval from the settings in minutes; 0 means off. */
  intervalMinutes: () => number;
  /** Fetches silently: `true` ok, `false` failed, `null` skipped (busy). */
  fetch: (path: string) => Promise<boolean | null>;
  /** Called once when `path` failed `FAILURES_BEFORE_WARNING` times in a row. */
  onWarning: (path: string) => void;
  now?: () => number;
}

/**
 * Fetches the active repository periodically, only while the window is focused or was focused
 * within the last 30 minutes.
 */
export class AutoFetchScheduler {
  private readonly deps: AutoFetchDeps;
  private readonly now: () => number;
  private timer: ReturnType<typeof setInterval> | undefined;
  private focused = true;
  private lastFocusAt: number;
  private readonly lastRun = new Map<string, number>();
  private readonly failures = new Map<string, number>();
  private readonly warned = new Set<string>();
  private running = false;

  constructor(deps: AutoFetchDeps) {
    this.deps = deps;
    this.now = deps.now ?? Date.now;
    this.lastFocusAt = this.now();
  }

  start(): void {
    if (this.timer) return;
    this.timer = setInterval(() => void this.tick(), TICK_MS);
  }

  stop(): void {
    clearInterval(this.timer);
    this.timer = undefined;
  }

  setFocused(focused: boolean): void {
    this.focused = focused;
    this.lastFocusAt = this.now();
  }

  /** Forgets a repository (closed tab). */
  forget(path: string): void {
    this.lastRun.delete(path);
    this.failures.delete(path);
    this.warned.delete(path);
  }

  private active(): boolean {
    return this.focused || this.now() - this.lastFocusAt <= FOCUS_GRACE_MS;
  }

  /** Runs one check; exposed for tests. */
  async tick(): Promise<void> {
    const path = this.deps.activePath();
    const minutes = this.deps.intervalMinutes();
    if (!path || minutes <= 0 || !this.active() || this.running) return;
    const now = this.now();
    const last = this.lastRun.get(path);
    if (last === undefined) {
      // First time this repository is watched: the interval starts now.
      this.lastRun.set(path, now);
      return;
    }
    if (now - last < minutes * 60_000) return;
    this.running = true;
    try {
      const result = await this.deps.fetch(path);
      if (result === null) return;
      this.lastRun.set(path, this.now());
      if (result) {
        this.failures.delete(path);
        this.warned.delete(path);
        return;
      }
      const count = (this.failures.get(path) ?? 0) + 1;
      this.failures.set(path, count);
      if (count >= FAILURES_BEFORE_WARNING && !this.warned.has(path)) {
        this.warned.add(path);
        this.deps.onWarning(path);
      }
    } finally {
      this.running = false;
    }
  }
}
