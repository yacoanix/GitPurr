import { beforeEach, describe, expect, it } from "vitest";
import {
  applyProgress,
  beginProgress,
  endProgress,
  markRefreshing,
  overallPercent,
  progressFor,
  resetProgress,
} from "./progress.svelte";

beforeEach(resetProgress);

describe("overallPercent", () => {
  it("maps each phase into its slice of the bar", () => {
    expect(overallPercent("receiving", 0)).toBe(25);
    expect(overallPercent("receiving", 100)).toBe(80);
    expect(overallPercent("resolving", 100)).toBe(98);
    expect(overallPercent("counting", 50)).toBeLessThan(overallPercent("receiving", 50));
  });

  it("clamps out-of-range values", () => {
    expect(overallPercent("writing", 500)).toBe(90);
    expect(overallPercent("writing", -5)).toBe(25);
  });
});

describe("progress state", () => {
  it("starts indeterminate and follows events", () => {
    beginProgress("/r", "fetch");
    expect(progressFor("/r")).toEqual({
      op: "fetch",
      phase: null,
      percent: 0,
      refreshing: false,
    });
    applyProgress({ path: "/r", op: "fetch", phase: "receiving", percent: 50 });
    expect(progressFor("/r")?.phase).toBe("receiving");
    expect(progressFor("/r")?.percent).toBe(overallPercent("receiving", 50));
  });

  it("turns indeterminate once the reload starts", () => {
    beginProgress("/r", "fetch");
    markRefreshing("/r");
    expect(progressFor("/r")?.refreshing).toBe(true);
    markRefreshing("/none");
    expect(progressFor("/none")).toBeNull();
  });

  it("never moves backwards when a later phase restarts at 0%", () => {
    beginProgress("/r", "pull");
    applyProgress({ path: "/r", op: "pull", phase: "receiving", percent: 100 });
    const high = progressFor("/r")?.percent ?? 0;
    applyProgress({ path: "/r", op: "pull", phase: "counting", percent: 1 });
    expect(progressFor("/r")?.percent).toBe(high);
    expect(progressFor("/r")?.phase).toBe("counting");
  });

  it("ignores events of other repositories, other operations and finished ones", () => {
    beginProgress("/r", "push");
    applyProgress({ path: "/other", op: "push", phase: "writing", percent: 10 });
    applyProgress({ path: "/r", op: "fetch", phase: "receiving", percent: 10 });
    expect(progressFor("/other")).toBeNull();
    expect(progressFor("/r")?.percent).toBe(0);
    endProgress("/r");
    applyProgress({ path: "/r", op: "push", phase: "writing", percent: 10 });
    expect(progressFor("/r")).toBeNull();
  });
});
