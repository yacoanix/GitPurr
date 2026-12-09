import { beforeEach, describe, expect, it, vi } from "vitest";
import { prefs } from "./prefs.svelte";
import { setDetailCollapsed, setSidebarWidth, toggleDetail, toggleSidebar } from "./layout";

beforeEach(() => {
  const data = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => data.get(k) ?? null,
    setItem: (k: string, v: string) => void data.set(k, v),
  });
  prefs.sidebarCollapsed = false;
  prefs.detailCollapsed = false;
});

describe("layout", () => {
  it("toggles the panels and persists them", () => {
    toggleSidebar();
    expect(prefs.sidebarCollapsed).toBe(true);
    toggleSidebar();
    expect(prefs.sidebarCollapsed).toBe(false);
    toggleDetail();
    expect(prefs.detailCollapsed).toBe(true);
    setDetailCollapsed(false);
    expect(prefs.detailCollapsed).toBe(false);
    expect(JSON.parse(localStorage.getItem("gitpurr.prefs") ?? "{}").detailCollapsed).toBe(false);
  });

  it("clamps the sidebar width", () => {
    setSidebarWidth(50);
    expect(prefs.sidebarWidth).toBe(180);
    setSidebarWidth(5000);
    expect(prefs.sidebarWidth).toBe(420);
  });
});
