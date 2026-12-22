import { clampSidebarWidth, prefs, savePrefs } from "#lib/stores/prefs.svelte.ts";

export function toggleSidebar(): void {
  prefs.sidebarCollapsed = !prefs.sidebarCollapsed;
  savePrefs();
}

export function toggleDetail(): void {
  prefs.detailCollapsed = !prefs.detailCollapsed;
  savePrefs();
}

export function setDetailCollapsed(collapsed: boolean): void {
  prefs.detailCollapsed = collapsed;
  savePrefs();
}

export function setSidebarWidth(width: number): void {
  prefs.sidebarWidth = clampSidebarWidth(width);
  savePrefs();
}
