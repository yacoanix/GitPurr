import type { GitCheck } from "#lib/api/system.ts";

export type OsKind = "windows" | "mac" | "linux";

export const IDENTITY_SKIPPED_KEY = "gitpurr.identitySkipped";

export function detectOs(nav: { platform?: string; userAgent?: string } | undefined): OsKind {
  const id = `${nav?.platform ?? ""} ${nav?.userAgent ?? ""}`;
  if (/win/i.test(id) && !/darwin/i.test(id)) return "windows";
  if (/mac|iphone|ipad/i.test(id)) return "mac";
  return "linux";
}

/** Download page or package command shown to a user without git. */
export const INSTALL_HINTS: Record<OsKind, { text: string; link: string | null }> = {
  windows: { text: "winget install --id Git.Git -e", link: "https://git-scm.com/download/win" },
  mac: { text: "xcode-select --install", link: "https://git-scm.com/download/mac" },
  linux: { text: "sudo apt install git", link: "https://git-scm.com/download/linux" },
};

/** The global identity is incomplete: commits would fail. */
export function needsIdentity(check: GitCheck): boolean {
  return check.available && (!check.identity.name || !check.identity.email);
}

/** Basic sanity check of the identity form. */
export function identityValid(name: string, email: string): boolean {
  return name.trim() !== "" && /^[^@\s]+@[^@\s]+$/.test(email.trim());
}

/** The form differs from the stored identity (trimmed comparison). */
export function identityChanged(
  name: string,
  email: string,
  current: { name: string | null; email: string | null },
): boolean {
  return name.trim() !== (current.name ?? "") || email.trim() !== (current.email ?? "");
}

/** git works but is older than the supported minimum: a non-blocking warning is shown. */
export function showOutdatedWarning(check: GitCheck | null, dismissed: boolean): boolean {
  return !!check && check.available && !check.meetsMinimum && !dismissed;
}

/** Keeps the last meaningful installer line short enough for the screen. */
export function progressText(line: string): string {
  const t = line.trim();
  return t.length > 120 ? `${t.slice(0, 117)}...` : t;
}
