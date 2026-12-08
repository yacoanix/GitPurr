import { describe, expect, it } from "vitest";
import { escapeHtml, highlightLine, languageFor } from "./highlight";

describe("languageFor", () => {
  it.each([
    ["src/app.ts", "typescript"],
    ["a/b/Main.TSX", "typescript"],
    ["x.mjs", "javascript"],
    ["src/lib.rs", "rust"],
    ["Cargo.toml", "ini"],
    ["index.html", "xml"],
    ["App.svelte", "xml"],
    ["config.yml", "yaml"],
    ["main.cpp", "cpp"],
    ["Program.cs", "csharp"],
    ["run.sh", "bash"],
  ])("%s -> %s", (path, lang) => {
    expect(languageFor(path)).toBe(lang);
  });

  it("returns null for unknown or extensionless files", () => {
    expect(languageFor("README")).toBeNull();
    expect(languageFor("photo.png")).toBeNull();
    expect(languageFor("dir.d/file")).toBeNull();
    expect(languageFor(".gitignore")).toBeNull();
  });
});

describe("highlightLine", () => {
  it("escapes plain text", () => {
    expect(highlightLine("<a & b>", null)).toBe("&lt;a &amp; b&gt;");
    expect(escapeHtml("x")).toBe("x");
  });

  it("wraps tokens in hljs spans", () => {
    expect(highlightLine("const a = 1;", "typescript")).toContain("hljs-keyword");
  });
});
