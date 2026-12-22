import { describe, expect, it } from "vitest";
import { translate, type MessageKey } from "#lib/i18n/core.ts";
import { formatAbsolute, formatDate } from "./format";

const NOW = Date.UTC(2026, 5, 15, 12, 0, 0);
const ago = (seconds: number) => NOW / 1000 - seconds;
const en = (k: MessageKey, p?: Record<string, string | number>) => translate("en", k, p);
const es = (k: MessageKey, p?: Record<string, string | number>) => translate("es", k, p);

describe("formatDate", () => {
  it("is relative below one week", () => {
    expect(formatDate(ago(10), NOW, "en", en)).toBe("just now");
    expect(formatDate(ago(5 * 60), NOW, "en", en)).toBe("5 min ago");
    expect(formatDate(ago(3 * 3600), NOW, "en", en)).toBe("3 h ago");
    expect(formatDate(ago(3 * 86400), NOW, "en", en)).toBe("3 d ago");
    expect(formatDate(ago(3 * 3600), NOW, "es", es)).toBe("hace 3 h");
  });

  it("clamps future timestamps", () => {
    expect(formatDate(ago(-500), NOW, "en", en)).toBe("just now");
  });

  it("uses a localized absolute date from one week on", () => {
    const text = formatDate(ago(8 * 86400), NOW, "en", en);
    expect(text).toMatch(/2026/);
    expect(text).not.toMatch(/ago/);
    expect(formatDate(ago(30 * 86400), NOW, "es", es)).toMatch(/2026/);
  });
  it("always uses the absolute date in absolute mode", () => {
    const now = 1_000_000_000_000;
    const recent = now / 1000 - 30;
    expect(formatDate(recent, now, "en", en, "absolute")).toBe(formatAbsolute(recent, "en"));
  });
});
