import en from "./en.json";
import es from "./es.json";

export type Locale = "en" | "es";
export type MessageKey = keyof typeof en;

export const LOCALES: readonly Locale[] = ["en", "es"];

const messages: Record<Locale, Record<string, string>> = { en, es };

/** Maps a BCP-47 language tag to a supported locale (es -> es, anything else -> en). */
export function detectLocale(language: string | undefined): Locale {
  return language?.toLowerCase().startsWith("es") ? "es" : "en";
}

/**
 * Translates `key` for `locale`, falling back to English and then to the key itself.
 * `{name}` placeholders are replaced from `params`.
 */
export function translate(
  locale: Locale,
  key: string,
  params?: Record<string, string | number>,
): string {
  const template = messages[locale][key] ?? messages.en[key] ?? key;
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in params ? String(params[name]) : match,
  );
}
