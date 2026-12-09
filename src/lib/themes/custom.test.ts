import { describe, expect, it } from "vitest";
import {
  contrastColor,
  customVars,
  defaultCustom,
  exportCustomTheme,
  importCustomTheme,
  normalizeHex,
  sanitizeCustom,
} from "./custom";

describe("custom theme", () => {
  it("normalizes hex colors", () => {
    expect(normalizeHex("#ABC")).toBe("#aabbcc");
    expect(normalizeHex(" #00D8FF ")).toBe("#00d8ff");
    expect(normalizeHex("red")).toBeNull();
    expect(normalizeHex("#12345")).toBeNull();
    expect(normalizeHex(5)).toBeNull();
  });

  it("round-trips through export and import", () => {
    const theme = { ...defaultCustom("light"), accent: "#ff0000" };
    const result = importCustomTheme(exportCustomTheme(theme));
    expect(result).toEqual({ ok: true, theme });
  });

  it("fills missing colors with the base defaults", () => {
    const result = importCustomTheme('{"base":"light","accent":"#123"}');
    expect(result).toEqual({
      ok: true,
      theme: { ...defaultCustom("light"), accent: "#112233" },
    });
  });

  it("rejects invalid JSON, shapes and colors", () => {
    expect(importCustomTheme("nope")).toEqual({ ok: false, error: "json" });
    expect(importCustomTheme("[]")).toEqual({ ok: false, error: "shape" });
    expect(importCustomTheme('{"base":"blue"}')).toEqual({ ok: false, error: "shape" });
    expect(importCustomTheme('{"base":"dark","accent":"nope"}')).toEqual({
      ok: false,
      error: "color",
    });
    expect(importCustomTheme('{"base":"dark","lanes":["#fff"]}')).toEqual({
      ok: false,
      error: "shape",
    });
    const lanes = Array(8).fill("#fff");
    lanes[3] = "bad";
    expect(importCustomTheme(JSON.stringify({ base: "dark", lanes }))).toEqual({
      ok: false,
      error: "color",
    });
  });

  it("sanitizes stored data leniently", () => {
    const theme = sanitizeCustom({ base: "light", accent: "zzz", text: "#000" });
    expect(theme.base).toBe("light");
    expect(theme.accent).toBe(defaultCustom("light").accent);
    expect(theme.text).toBe("#000000");
    expect(sanitizeCustom(null)).toEqual(defaultCustom("dark"));
  });

  it("emits no variables for the defaults and derived ones for edits", () => {
    expect(customVars(defaultCustom("dark"))).toEqual({});
    const vars = customVars({ ...defaultCustom("dark"), accent: "#ffffff", background: "#000000" });
    expect(vars["--accent"]).toBe("#ffffff");
    expect(vars["--accent-contrast"]).toBe("#121024");
    expect(vars["--bg"]).toBe("#000000");
    expect(vars["--surface-1"]).toBeUndefined();
    const lanes = defaultCustom("dark").lanes;
    lanes[2] = "#010203";
    expect(customVars({ ...defaultCustom("dark"), lanes })["--lane-2"]).toBe("#010203");
  });

  it("picks a readable contrast color", () => {
    expect(contrastColor("#000000")).toBe("#ffffff");
    expect(contrastColor("#ffffff")).toBe("#121024");
  });
});
