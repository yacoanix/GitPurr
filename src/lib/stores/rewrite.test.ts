import { describe, expect, it, vi } from "vitest";

vi.mock("#lib/api/ops.ts", () => ({ getRebasePlan: vi.fn(), getRewriteScope: vi.fn() }));
vi.mock("#lib/api/repo.ts", () => ({ errorMessage: (e: unknown) => String(e) }));
vi.mock("#lib/stores/dialogs.svelte.ts", () => ({ askConfirm: vi.fn(), askPrompt: vi.fn() }));
vi.mock("#lib/stores/ops.svelte.ts", () => ({ getRepoOps: vi.fn(), warn: vi.fn() }));
vi.mock("#lib/stores/prefs.svelte.ts", () => ({ prefs: { confirmDestructive: true } }));

import { joinMessage, splitMessage } from "./rewrite";
import { resolveShortcut } from "./shortcuts";

describe("message helpers", () => {
  it("splits a message into summary and body", () => {
    expect(splitMessage("fix: bug\n\nlong\ndescription\n")).toEqual({
      summary: "fix: bug",
      body: "long\ndescription",
    });
    expect(splitMessage("only summary")).toEqual({ summary: "only summary", body: "" });
    expect(splitMessage("a\r\n\r\nb")).toEqual({ summary: "a", body: "b" });
  });

  it("joins summary and body with a blank line", () => {
    expect(joinMessage(" title ", " body ")).toBe("title\n\nbody");
    expect(joinMessage("title", "  ")).toBe("title");
  });

  it("round-trips", () => {
    const message = "title\n\nline one\nline two";
    const { summary, body } = splitMessage(message);
    expect(joinMessage(summary, body)).toBe(message);
  });
});

describe("undo shortcuts", () => {
  const key = (k: string, shiftKey = false) => ({
    key: k,
    ctrlKey: true,
    metaKey: false,
    shiftKey,
    altKey: false,
  });

  it("maps Ctrl+Z and Ctrl+Shift+Z outside text fields", () => {
    expect(resolveShortcut(key("z"), false, "other")?.shortcut.id).toBe("undo");
    expect(resolveShortcut(key("Z", true), false, "other")?.shortcut.id).toBe("redo");
    expect(resolveShortcut(key("y"), false, "other")?.shortcut.id).toBe("redo");
  });

  it("leaves Ctrl+Z to text fields", () => {
    expect(resolveShortcut(key("z"), true, "other")).toBeNull();
  });
});
