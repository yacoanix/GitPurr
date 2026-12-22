import type { OtherInstall } from "#lib/api/updater.ts";

/** Comparable form of a Windows folder: backslashes, no trailing separator, lowercase. */
export function installKey(path: string): string {
  return path.replace(/\//g, "\\").replace(/\\+$/, "").toLowerCase();
}

/** Other installs whose warning was not dismissed. */
export function visibleInstalls(found: OtherInstall[], dismissed: string[]): OtherInstall[] {
  const hidden = new Set(dismissed.map(installKey));
  return found.filter((i) => !hidden.has(installKey(i.path)));
}
