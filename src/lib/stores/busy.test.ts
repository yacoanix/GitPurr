import { beforeEach, describe, expect, it } from "vitest";
import {
  BUSY_SHOW_DELAY_MS,
  LONG_BUSY_MS,
  beginBusy,
  busyState,
  resetBusy,
  summarizeBusy,
  trackBusy,
} from "./busy.svelte";

beforeEach(resetBusy);

describe("busy registry", () => {
  it("registers and removes entries; end is idempotent", () => {
    const end = beginBusy("a", { now: 0 });
    beginBusy("b", { now: 0 });
    expect(busyState.entries).toHaveLength(2);
    end();
    end();
    expect(busyState.entries.map((e) => e.label)).toEqual(["b"]);
  });

  it("trackBusy releases the entry on success and on failure", async () => {
    await trackBusy("ok", async () => {
      expect(busyState.entries).toHaveLength(1);
    });
    await expect(
      trackBusy("bad", async () => {
        throw new Error("x");
      }),
    ).rejects.toThrow("x");
    expect(busyState.entries).toHaveLength(0);
  });

  it("hides fast operations and shows slow ones", () => {
    beginBusy("fast", { now: 1000 });
    expect(summarizeBusy(busyState.entries, 1000 + BUSY_SHOW_DELAY_MS - 1, null)).toBeNull();
    const s = summarizeBusy(busyState.entries, 1000 + BUSY_SHOW_DELAY_MS, null);
    expect(s).toMatchObject({ label: "fast", count: 1, slow: false });
  });

  it("flags operations running longer than the long threshold", () => {
    beginBusy("old", { now: 0 });
    beginBusy("new", { now: 5000 });
    const s = summarizeBusy(busyState.entries, LONG_BUSY_MS, null);
    expect(s).toMatchObject({ label: "old", count: 2, slow: true });
  });

  it("only shows operations of the active repository or app-wide ones", () => {
    beginBusy("other", { repo: "/b", now: 0 });
    expect(summarizeBusy(busyState.entries, 5000, "/a")).toBeNull();
    beginBusy("global", { now: 0 });
    expect(summarizeBusy(busyState.entries, 5000, "/a")?.label).toBe("global");
    expect(summarizeBusy(busyState.entries, 5000, "/b")?.count).toBe(2);
  });
});
