import type { TextEncodingArg, TextEncodingId } from "#lib/api/encoding.ts";
import { encodingArg } from "#lib/stores/encoding.ts";
import { prefs } from "#lib/stores/prefs.svelte.ts";

/** View-only encodings picked in the diff header; never persisted. */
const overrides: Record<string, TextEncodingId> = $state({});

function overrideKey(repoPath: string, filePath: string): string {
  return `${repoPath}\0${filePath}`;
}

/** The encoding picked for `filePath` in this session, if any. */
export function fileEncodingOverride(repoPath: string, filePath: string): TextEncodingId | null {
  return overrides[overrideKey(repoPath, filePath)] ?? null;
}

/** Sets (or, with `null`, clears) the view-only encoding of one file. */
export function setFileEncodingOverride(
  repoPath: string,
  filePath: string,
  id: TextEncodingId | null,
): void {
  const key = overrideKey(repoPath, filePath);
  if (id === null) delete overrides[key];
  else overrides[key] = id;
}

/** Encoding setting of a repository: its own, or `null` when it follows the global one. */
export function repoEncoding(repoPath: string): TextEncodingId | null {
  return prefs.repoEncodings[repoPath] ?? null;
}

/** What to send to the backend to read `filePath` of `repoPath` (`undefined`: automatic). */
export function encodingFor(repoPath: string, filePath: string): TextEncodingArg | undefined {
  return encodingArg({
    override: fileEncodingOverride(repoPath, filePath),
    repo: repoEncoding(repoPath),
    global: prefs.textEncoding,
  });
}
