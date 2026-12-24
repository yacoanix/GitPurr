import { describe, expect, it } from "vitest";
import { PALETTE_RECENT_MAX, parsePrefs, rememberPaletteCommand } from "./prefs.svelte";
import { resolveShortcut, type KeyLike } from "./shortcuts";

const key = (k: string, mods: Partial<KeyLike> = {}): KeyLike => ({
  key: k,
  ctrlKey: true,
  metaKey: false,
  shiftKey: false,
  altKey: false,
  ...mods,
});

describe("command palette", () => {
  it("opens with Ctrl+K and Ctrl+P, also while typing", () => {
    for (const k of ["k", "p"]) {
      expect(resolveShortcut(key(k), true, "other")?.shortcut.id).toBe("commandPalette");
    }
    // Push keeps its combo.
    expect(resolveShortcut(key("P", { shiftKey: true }), false, "other")?.shortcut.id).toBe("push");
  });

  it("remembers recent commands, newest first and capped", () => {
    let recent: string[] = [];
    for (let i = 0; i < PALETTE_RECENT_MAX + 3; i++)
      recent = rememberPaletteCommand(recent, `c${i}`);
    recent = rememberPaletteCommand(recent, "c5");
    expect(recent[0]).toBe("c5");
    expect(recent).toHaveLength(PALETTE_RECENT_MAX);
    expect(new Set(recent).size).toBe(recent.length);
    expect(parsePrefs(JSON.stringify({ paletteRecent: ["a", 1] })).paletteRecent).toEqual(["a"]);
  });
});
