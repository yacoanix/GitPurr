/** What the "ignore" entries of an untracked file would add to `.gitignore`. */
export interface IgnoreOptions {
  /** Extension without the dot (`log`); `null` for files without one (`Makefile`, `.env`). */
  extension: string | null;
  /** Folder containing the file (`src/out`); `null` for files at the repository root. */
  folder: string | null;
}

/** Extension and folder a file could be ignored by; mirrors the backend's rules. */
export function ignoreOptions(filePath: string): IgnoreOptions {
  const clean = filePath.replace(/^\/+|\/+$/g, "");
  const slash = clean.lastIndexOf("/");
  const name = clean.slice(slash + 1);
  const dot = name.lastIndexOf(".");
  return {
    extension: dot > 0 && dot < name.length - 1 ? name.slice(dot + 1) : null,
    folder: slash > 0 ? clean.slice(0, slash) : null,
  };
}
