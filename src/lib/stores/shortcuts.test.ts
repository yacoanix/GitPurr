import { describe, expect, it } from "vitest";
import {
  SHORTCUTS,
  formatCombo,
  isTypingTarget,
  keyCaps,
  matchesCombo,
  parseCombo,
  resolveShortcut,
  shortcutHint,
  withHint,
  type KeyLike,
} from "./shortcuts";

function key(k: string, mods: Partial<KeyLike> = {}): KeyLike {
  return { key: k, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...mods };
}

describe("combo parsing and matching", () => {
  it("parses modifiers and key", () => {
    expect(parseCombo("Mod+Shift+F")).toEqual({ mod: true, shift: true, alt: false, key: "f" });
    expect(parseCombo("F5")).toEqual({ mod: false, shift: false, alt: false, key: "f5" });
    expect(parseCombo("Esc").key).toBe("escape");
  });

  it("uses Ctrl on Windows/Linux and Cmd on macOS", () => {
    expect(matchesCombo(key("o", { ctrlKey: true }), "Mod+O", "other")).toBe(true);
    expect(matchesCombo(key("o", { metaKey: true }), "Mod+O", "other")).toBe(false);
    expect(matchesCombo(key("o", { metaKey: true }), "Mod+O", "mac")).toBe(true);
    expect(matchesCombo(key("o", { ctrlKey: true }), "Mod+O", "mac")).toBe(false);
  });

  it("compares shift and alt exactly", () => {
    const ctrlShiftF = key("F", { ctrlKey: true, shiftKey: true });
    expect(matchesCombo(ctrlShiftF, "Mod+Shift+F", "other")).toBe(true);
    expect(matchesCombo(ctrlShiftF, "Mod+F", "other")).toBe(false);
    expect(matchesCombo(key("f", { ctrlKey: true }), "Mod+Shift+F", "other")).toBe(false);
    expect(matchesCombo(key("f", { ctrlKey: true, altKey: true }), "Mod+F", "other")).toBe(false);
  });

  it("matches symbols and bare keys", () => {
    expect(matchesCombo(key(",", { ctrlKey: true }), "Mod+,", "other")).toBe(true);
    expect(matchesCombo(key("/", { ctrlKey: true }), "Mod+/", "other")).toBe(true);
    expect(matchesCombo(key("?", { shiftKey: true }), "?", "other")).toBe(true);
    expect(matchesCombo(key("F5"), "F5", "other")).toBe(true);
    expect(
      matchesCombo(key("Tab", { ctrlKey: true, shiftKey: true }), "Mod+Shift+Tab", "other"),
    ).toBe(true);
  });
});

describe("file history shortcut", () => {
  it("opens the file history picker with Ctrl+Shift+K", () => {
    const event = key("K", { ctrlKey: true, shiftKey: true });
    expect(resolveShortcut(event, false, "other")?.shortcut.id).toBe("fileHistory");
    expect(shortcutHint("fileHistory", "other")).toBe("Ctrl+Shift+K");
  });
});

describe("registry", () => {
  it("has unique ids and no combo shared by two dispatched shortcuts", () => {
    const ids = SHORTCUTS.map((s) => s.id);
    expect(new Set(ids).size).toBe(ids.length);
    const combos = SHORTCUTS.filter((s) => !s.external).flatMap((s) => s.combos);
    expect(new Set(combos).size).toBe(combos.length);
  });

  it("resolves the default bindings", () => {
    const id = (k: KeyLike) => resolveShortcut(k, false, "other")?.shortcut.id;
    expect(id(key("o", { ctrlKey: true }))).toBe("openRepo");
    expect(id(key("t", { ctrlKey: true }))).toBe("newTab");
    expect(id(key("w", { ctrlKey: true }))).toBe("closeTab");
    expect(id(key("Tab", { ctrlKey: true }))).toBe("nextTab");
    expect(id(key("Tab", { ctrlKey: true, shiftKey: true }))).toBe("prevTab");
    expect(id(key("3", { ctrlKey: true }))).toBe("goTab");
    expect(id(key("F5"))).toBe("refresh");
    expect(id(key("r", { ctrlKey: true }))).toBe("refresh");
    expect(id(key("F", { ctrlKey: true, shiftKey: true }))).toBe("fetch");
    expect(id(key("L", { ctrlKey: true, shiftKey: true }))).toBe("pull");
    expect(id(key("P", { ctrlKey: true, shiftKey: true }))).toBe("push");
    expect(id(key("B", { ctrlKey: true, shiftKey: true }))).toBe("newBranch");
    expect(id(key("S", { ctrlKey: true, shiftKey: true }))).toBe("stash");
    expect(id(key("O", { ctrlKey: true, shiftKey: true }))).toBe("popStash");
    expect(id(key("b", { ctrlKey: true }))).toBe("toggleSidebar");
    expect(id(key("j", { ctrlKey: true }))).toBe("toggleDetail");
    expect(id(key(",", { ctrlKey: true }))).toBe("settings");
    expect(id(key("/", { ctrlKey: true }))).toBe("shortcuts");
    expect(id(key("?", { shiftKey: true }))).toBe("shortcuts");
  });

  it("leaves search and escape to their owners", () => {
    expect(resolveShortcut(key("f", { ctrlKey: true }), false, "other")).toBeNull();
    expect(resolveShortcut(key("Escape"), false, "other")).toBeNull();
  });

  it("ignores most shortcuts while typing", () => {
    expect(resolveShortcut(key("o", { ctrlKey: true }), true, "other")).toBeNull();
    expect(resolveShortcut(key("?", { shiftKey: true }), true, "other")).toBeNull();
    expect(resolveShortcut(key(",", { ctrlKey: true }), true, "other")?.shortcut.id).toBe(
      "settings",
    );
    expect(resolveShortcut(key("/", { ctrlKey: true }), true, "other")?.shortcut.id).toBe(
      "shortcuts",
    );
  });

  it("detects typing targets", () => {
    expect(isTypingTarget({ tagName: "INPUT", type: "text" })).toBe(true);
    expect(isTypingTarget({ tagName: "input" })).toBe(true);
    expect(isTypingTarget({ tagName: "INPUT", type: "checkbox" })).toBe(false);
    expect(isTypingTarget({ tagName: "TEXTAREA" })).toBe(true);
    expect(isTypingTarget({ tagName: "DIV", isContentEditable: true })).toBe(true);
    expect(isTypingTarget({ tagName: "BUTTON" })).toBe(false);
    expect(isTypingTarget(null)).toBe(false);
  });
});

describe("labels", () => {
  it("formats combos per platform", () => {
    expect(formatCombo("Mod+Shift+F", "other")).toBe("Ctrl+Shift+F");
    expect(formatCombo("Mod+Shift+F", "mac")).toBe("⌘⇧F");
    expect(keyCaps("Mod+Shift+Tab", "other")).toEqual(["Ctrl", "Shift", "Tab"]);
    expect(keyCaps("Escape", "other")).toEqual(["Esc"]);
    expect(keyCaps("Mod+,", "other")).toEqual(["Ctrl", ","]);
    expect(formatCombo("Mod+1…9", "other")).toBe("Ctrl+1…9");
  });

  it("builds tooltip hints", () => {
    expect(shortcutHint("fetch", "other")).toBe("Ctrl+Shift+F");
    expect(withHint("Fetch", "push", "other")).toBe("Fetch (Ctrl+Shift+P)");
  });
});
