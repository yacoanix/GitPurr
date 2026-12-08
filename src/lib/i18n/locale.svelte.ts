import { detectLocale, translate, type Locale, type MessageKey } from "./core";

const initial: Locale = detectLocale(
  typeof navigator === "undefined" ? undefined : navigator.language,
);

let current = $state<Locale>(initial);

export const i18n = {
  get locale(): Locale {
    return current;
  },
};

export function setLocale(locale: Locale): void {
  current = locale;
  if (typeof document !== "undefined") document.documentElement.lang = locale;
}

/** Reactive translation: reads the current locale, so callers re-render on `setLocale`. */
export function t(key: MessageKey, params?: Record<string, string | number>): string {
  return translate(current, key, params);
}
