import { beforeEach, describe, expect, it, vi } from "vitest";

const checkForUpdate = vi.fn();
const relaunchApp = vi.fn();
vi.mock("#lib/api/updater.ts", () => ({
  checkForUpdate: () => checkForUpdate(),
  relaunchApp: () => relaunchApp(),
}));

import { prefs } from "./prefs.svelte";
import {
  checkUpdates,
  dismissUpdate,
  downloadPercent,
  installUpdate,
  scheduleStartupCheck,
  updater,
} from "./updater.svelte";

function fakeUpdate(install = vi.fn().mockResolvedValue(undefined)) {
  return { version: "1.2.3", notes: null, needsAdmin: false, install };
}

beforeEach(() => {
  vi.restoreAllMocks();
  vi.spyOn(console, "warn").mockImplementation(() => {});
  checkForUpdate.mockReset();
  relaunchApp.mockReset();
  updater.phase = "idle";
  updater.version = null;
  updater.needsAdmin = false;
  updater.percent = null;
  updater.result = null;
  updater.error = null;
  prefs.autoCheckUpdates = true;
});

describe("downloadPercent", () => {
  it("computes and clamps the percentage", () => {
    expect(downloadPercent(50, 200)).toBe(25);
    expect(downloadPercent(300, 200)).toBe(100);
  });
  it("is null without a known size", () => {
    expect(downloadPercent(10, null)).toBeNull();
    expect(downloadPercent(10, 0)).toBeNull();
  });
});

describe("checkUpdates", () => {
  it("offers the update when one exists", async () => {
    checkForUpdate.mockResolvedValue(fakeUpdate());
    expect(await checkUpdates(false)).toBe("available");
    expect(updater.version).toBe("1.2.3");
    expect(updater.phase).toBe("idle");
  });

  it("flags updates that need administrator permission", async () => {
    checkForUpdate.mockResolvedValue({ ...fakeUpdate(), needsAdmin: true });
    await checkUpdates(false);
    expect(updater.needsAdmin).toBe(true);
    checkForUpdate.mockResolvedValue(null);
    await checkUpdates(false);
    expect(updater.needsAdmin).toBe(false);
  });

  it("reports up to date", async () => {
    checkForUpdate.mockResolvedValue(null);
    expect(await checkUpdates(false)).toBe("up-to-date");
    expect(updater.result).toBe("up-to-date");
    expect(updater.version).toBeNull();
  });

  it("shows failures of a manual check", async () => {
    checkForUpdate.mockRejectedValue(new Error("offline"));
    expect(await checkUpdates(false)).toBe("error");
    expect(updater.error).toBe("offline");
    expect(updater.result).toBe("error");
  });

  it("keeps failures of a silent check out of the UI", async () => {
    checkForUpdate.mockRejectedValue(new Error("offline"));
    expect(await checkUpdates(true)).toBe("error");
    expect(updater.error).toBeNull();
    expect(updater.result).toBeNull();
    expect(console.warn).toHaveBeenCalled();
  });
});

describe("installUpdate", () => {
  it("downloads with progress, then relaunches", async () => {
    const install = vi.fn(async (onProgress: (d: number, t: number | null) => void) => {
      onProgress(50, 100);
      expect(updater.percent).toBe(50);
    });
    checkForUpdate.mockResolvedValue(fakeUpdate(install));
    await checkUpdates(true);
    await installUpdate();
    expect(install).toHaveBeenCalled();
    expect(relaunchApp).toHaveBeenCalled();
    expect(updater.phase).toBe("installing");
  });

  it("recovers from an install failure", async () => {
    checkForUpdate.mockResolvedValue(fakeUpdate(vi.fn().mockRejectedValue("disk full")));
    await checkUpdates(true);
    await installUpdate();
    expect(relaunchApp).not.toHaveBeenCalled();
    expect(updater.phase).toBe("idle");
    expect(updater.error).toBe("disk full");
  });

  it("does nothing without a pending update", async () => {
    await installUpdate();
    expect(updater.phase).toBe("idle");
  });
});

describe("dismissUpdate", () => {
  it("hides the offer", async () => {
    checkForUpdate.mockResolvedValue(fakeUpdate());
    await checkUpdates(true);
    dismissUpdate();
    expect(updater.version).toBeNull();
  });
});

describe("scheduleStartupCheck", () => {
  it("checks after the delay", async () => {
    vi.useFakeTimers();
    checkForUpdate.mockResolvedValue(null);
    scheduleStartupCheck(false, 100);
    expect(checkForUpdate).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(100);
    expect(checkForUpdate).toHaveBeenCalledTimes(1);
    vi.useRealTimers();
  });

  it("is skipped in dev builds and when turned off", async () => {
    vi.useFakeTimers();
    scheduleStartupCheck(true, 100);
    prefs.autoCheckUpdates = false;
    scheduleStartupCheck(false, 100);
    await vi.advanceTimersByTimeAsync(200);
    expect(checkForUpdate).not.toHaveBeenCalled();
    vi.useRealTimers();
  });

  it("can be cancelled", async () => {
    vi.useFakeTimers();
    scheduleStartupCheck(false, 100)();
    await vi.advanceTimersByTimeAsync(200);
    expect(checkForUpdate).not.toHaveBeenCalled();
    vi.useRealTimers();
  });
});
