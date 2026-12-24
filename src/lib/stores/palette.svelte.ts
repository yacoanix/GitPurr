import { prefs, rememberPaletteCommand, savePrefs } from "#lib/stores/prefs.svelte.ts";

export const paletteUi: { open: boolean } = $state({ open: false });

export function togglePalette(): void {
  paletteUi.open = !paletteUi.open;
}

export function closePalette(): void {
  paletteUi.open = false;
}

/** Remembers `id` as the most recently used command. */
export function recordPaletteUse(id: string): void {
  prefs.paletteRecent = rememberPaletteCommand(prefs.paletteRecent, id);
  savePrefs();
}
