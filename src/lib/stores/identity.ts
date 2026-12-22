import type { RepoIdentityStatus } from "#lib/api/identity.ts";

/** Whether the repository commits as someone else than its account expects (and was not ignored). */
export function identityMismatch(
  status: RepoIdentityStatus | null,
  path: string,
  ignored: readonly string[],
): boolean {
  return !!status && !status.matches && !!status.expected && !ignored.includes(path);
}

/** Several accounts could own the repository and the user has not said which (and not ignored). */
export function identityAmbiguous(
  status: RepoIdentityStatus | null,
  path: string,
  ignored: readonly string[],
): boolean {
  return !!status && status.ambiguous && status.candidates.length > 1 && !ignored.includes(path);
}

/** `Name <email>` for display; missing parts are left out. */
export function formatIdentity(name: string | null, email: string | null): string {
  if (name && email) return `${name} <${email}>`;
  return email ?? name ?? "";
}
