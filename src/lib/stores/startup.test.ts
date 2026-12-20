import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { awaitStartup } from "./startup";

describe("awaitStartup", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  async function settledAt(promise: Promise<void>, ms: number): Promise<boolean> {
    let done = false;
    void promise.then(() => (done = true));
    await vi.advanceTimersByTimeAsync(ms);
    return done;
  }

  it("waits for the minimum time even when tasks are instant", async () => {
    const p = awaitStartup([Promise.resolve()], 400, 8000);
    expect(await settledAt(p, 399)).toBe(false);
    expect(await settledAt(p, 1)).toBe(true);
  });

  it("waits for slow tasks and ignores failures", async () => {
    const slow = new Promise<void>((_, reject) => setTimeout(() => reject(new Error("x")), 1000));
    const p = awaitStartup([slow], 400, 8000);
    expect(await settledAt(p, 999)).toBe(false);
    expect(await settledAt(p, 1)).toBe(true);
  });

  it("gives up at the timeout", async () => {
    const p = awaitStartup([new Promise(() => {})], 400, 8000);
    expect(await settledAt(p, 7999)).toBe(false);
    expect(await settledAt(p, 1)).toBe(true);
  });
});
