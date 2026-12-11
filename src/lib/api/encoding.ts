/** Text encodings the backend can decode file contents with (besides `auto`). */
export const TEXT_ENCODINGS = [
  "utf-8",
  "windows-1252",
  "iso-8859-1",
  "iso-8859-15",
  "utf-16le",
  "utf-16be",
  "shift_jis",
  "gbk",
  "euc-kr",
  "windows-1251",
  "koi8-r",
] as const;

export type ExplicitEncoding = (typeof TEXT_ENCODINGS)[number];

/** A text encoding setting: `auto` detects it from the file contents. */
export type TextEncodingId = "auto" | ExplicitEncoding;

export const TEXT_ENCODING_IDS: readonly TextEncodingId[] = ["auto", ...TEXT_ENCODINGS];

export function isTextEncodingId(value: unknown): value is TextEncodingId {
  return typeof value === "string" && (TEXT_ENCODING_IDS as readonly string[]).includes(value);
}

/** What the backend needs to turn the bytes of a file into text. */
export interface TextEncodingArg {
  mode: TextEncodingId;
  /** Explicit encoding used when `auto` cannot tell. */
  fallback?: ExplicitEncoding;
  /** The user picked this encoding for the file: it beats `.gitattributes`. */
  forced?: boolean;
}

/** Compact names for tight spaces; `auto` has no fixed name (it is translated). */
export const SHORT_ENCODING_NAMES: Record<ExplicitEncoding, string> = {
  "utf-8": "UTF-8",
  "windows-1252": "Windows-1252",
  "iso-8859-1": "ISO-8859-1",
  "iso-8859-15": "ISO-8859-15",
  "utf-16le": "UTF-16LE",
  "utf-16be": "UTF-16BE",
  shift_jis: "Shift_JIS",
  gbk: "GBK",
  "euc-kr": "EUC-KR",
  "windows-1251": "Windows-1251",
  "koi8-r": "KOI8-R",
};
