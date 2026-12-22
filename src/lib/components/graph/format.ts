import type { MessageKey } from "#lib/i18n/index.ts";

type Translate = (key: MessageKey, params?: Record<string, string | number>) => string;

const WEEK = 7 * 24 * 3600;
const formatters = new Map<string, Intl.DateTimeFormat>();

function formatter(locale: string): Intl.DateTimeFormat {
  let f = formatters.get(locale);
  if (!f) {
    f = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" });
    formatters.set(locale, f);
  }
  return f;
}

/** Localized absolute date and time of a unix timestamp (seconds). */
export function formatAbsolute(unixSeconds: number, locale: string): string {
  return formatter(locale).format(new Date(unixSeconds * 1000));
}

/**
 * "3 h ago" style text for timestamps younger than a week, localized absolute
 * date otherwise. `nowMs` is injected to keep it testable.
 */
export function formatDate(
  unixSeconds: number,
  nowMs: number,
  locale: string,
  translate: Translate,
  mode: "relative" | "absolute" = "relative",
): string {
  if (mode === "absolute") return formatAbsolute(unixSeconds, locale);
  const diff = Math.max(0, Math.floor(nowMs / 1000 - unixSeconds));
  if (diff >= WEEK) return formatAbsolute(unixSeconds, locale);
  if (diff < 60) return translate("date.now");
  if (diff < 3600) return translate("date.minutes", { n: Math.floor(diff / 60) });
  if (diff < 86400) return translate("date.hours", { n: Math.floor(diff / 3600) });
  return translate("date.days", { n: Math.floor(diff / 86400) });
}
