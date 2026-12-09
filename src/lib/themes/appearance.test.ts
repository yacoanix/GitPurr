import { describe, expect, it } from "vitest";
import { DIFF_FONTS, clampUiFontSize, diffFontStack, isDiffFont } from "./appearance";

describe("appearance", () => {
  it("clamps the UI font size to 12-16", () => {
    expect(clampUiFontSize(8)).toBe(12);
    expect(clampUiFontSize(14.4)).toBe(14);
    expect(clampUiFontSize(30)).toBe(16);
    expect(clampUiFontSize(Number.NaN)).toBe(14);
  });

  it("resolves diff fonts with a default fallback", () => {
    expect(isDiffFont("fira")).toBe(true);
    expect(isDiffFont("comic")).toBe(false);
    expect(diffFontStack("fira")).toContain("Fira Code");
    expect(diffFontStack("nope")).toBe(DIFF_FONTS[0].stack);
  });
});
