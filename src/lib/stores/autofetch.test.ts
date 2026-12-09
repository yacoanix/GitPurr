import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AutoFetchScheduler, FOCUS_GRACE_MS, TICK_MS } from "./autofetch";

const MIN = 60_000;

function setup(options: { minutes?: number; path?: string | null } = {}) {
  const state = { minutes: options.minutes ?? 10, path: options.path ?? ("/r" as string | null) };
  const fetch = vi.fn<(path: string) => Promise<boolean | null>>(async () => true);
  const onWarning = vi.fn();
  const scheduler = new AutoFetchScheduler({
    activePath: () => state.path,
    intervalMinutes: () => state.minutes,
    fetch,
    onWarning,
    now: () => Date.now(),
  });
  scheduler.start();
  return { state, fetch, onWarning, scheduler };
}

async function advance(ms: number): Promise<void> {
  await vi.advanceTimersByTimeAsync(ms);
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("AutoFetchScheduler", () => {
  it("fetches the active repository once per interval", async () => {
    const { fetch, scheduler } = setup();
    await advance(5 * MIN);
    expect(fetch).not.toHaveBeenCalled();
    await advance(5 * MIN + TICK_MS);
    expect(fetch).toHaveBeenCalledTimes(1);
    expect(fetch).toHaveBeenCalledWith("/r");
    await advance(10 * MIN);
    expect(fetch).toHaveBeenCalledTimes(2);
    scheduler.stop();
  });

  it("does nothing when turned off or without an active repository", async () => {
    const { state, fetch, scheduler } = setup({ minutes: 0 });
    await advance(60 * MIN);
    expect(fetch).not.toHaveBeenCalled();
    state.minutes = 5;
    state.path = null;
    await advance(60 * MIN);
    expect(fetch).not.toHaveBeenCalled();
    scheduler.stop();
  });

  it("pauses when the window stayed unfocused for more than 30 minutes", async () => {
    const { fetch, scheduler } = setup({ minutes: 5 });
    scheduler.setFocused(false);
    await advance(FOCUS_GRACE_MS);
    const during = fetch.mock.calls.length;
    expect(during).toBeGreaterThan(0);
    await advance(20 * MIN);
    expect(fetch.mock.calls.length).toBe(during);
    scheduler.setFocused(true);
    await advance(6 * MIN);
    expect(fetch.mock.calls.length).toBeGreaterThan(during);
    scheduler.stop();
  });

  it("warns once after three consecutive failures and resets on success", async () => {
    const { fetch, onWarning, scheduler } = setup({ minutes: 5 });
    fetch.mockResolvedValue(false);
    await advance(5 * MIN + TICK_MS);
    await advance(5 * MIN + TICK_MS);
    expect(onWarning).not.toHaveBeenCalled();
    await advance(5 * MIN + TICK_MS);
    expect(onWarning).toHaveBeenCalledTimes(1);
    await advance(15 * MIN);
    expect(onWarning).toHaveBeenCalledTimes(1);
    fetch.mockResolvedValue(true);
    await advance(5 * MIN + TICK_MS);
    fetch.mockResolvedValue(false);
    await advance(10 * MIN + 2 * TICK_MS);
    expect(onWarning).toHaveBeenCalledTimes(1);
    scheduler.stop();
  });

  it("retries soon when the fetch was skipped because of another operation", async () => {
    const { fetch, scheduler } = setup({ minutes: 5 });
    fetch.mockResolvedValueOnce(null);
    await advance(5 * MIN + TICK_MS);
    expect(fetch).toHaveBeenCalledTimes(1);
    await advance(TICK_MS);
    expect(fetch).toHaveBeenCalledTimes(2);
    scheduler.stop();
  });

  it("starts the interval again for a repository that was forgotten", async () => {
    const { fetch, scheduler } = setup({ minutes: 5 });
    await advance(5 * MIN + TICK_MS);
    expect(fetch).toHaveBeenCalledTimes(1);
    scheduler.forget("/r");
    await advance(4 * MIN);
    expect(fetch).toHaveBeenCalledTimes(1);
    scheduler.stop();
  });
});
