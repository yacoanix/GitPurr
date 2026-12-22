import type { ExplicitEncoding, TextEncodingArg, TextEncodingId } from "#lib/api/encoding.ts";

/** The settings a file's encoding is resolved from. */
export interface EncodingSources {
  /** View-only choice for this file (diff header); wins over everything. */
  override?: TextEncodingId | null;
  /** Per-repository setting; `null` or missing inherits the global one. */
  repo?: TextEncodingId | null;
  global: TextEncodingId;
}

function explicit(id: TextEncodingId | null | undefined): ExplicitEncoding | undefined {
  return id && id !== "auto" ? id : undefined;
}

/**
 * Encoding to send with a request, or `undefined` for plain automatic detection.
 * `.gitattributes` is resolved by the backend: it sits between the override and the settings.
 */
export function encodingArg(src: EncodingSources): TextEncodingArg | undefined {
  if (src.override) return { mode: src.override, forced: true, fallback: explicit(src.repo) };
  const mode = src.repo ?? src.global;
  if (mode !== "auto") return { mode };
  const fallback = explicit(src.global);
  return fallback ? { mode, fallback } : undefined;
}

/** Stable text for cache keys and change detection. */
export function encodingKey(arg: TextEncodingArg | undefined): string {
  return arg ? `${arg.mode}/${arg.fallback ?? ""}/${arg.forced ? "f" : ""}` : "";
}
