import { t } from "#lib/i18n/index.ts";

export type UrlKind = "https" | "ssh" | "git" | "file" | "scp" | "local";

export const CLONE_PARENT_KEY = "gitpurr.cloneParent";
export const INIT_PARENT_KEY = "gitpurr.initParent";

const WIN_PATH = /^[A-Za-z]:[\\/]/;
const SCP_LIKE = /^[A-Za-z0-9._-]+@[A-Za-z0-9._-]+:(?!\/\/).+/;

/**
 * Kind of a clone source, or `null` when git cannot clone from it. Accepts http(s), ssh, git
 * and file URLs, scp-like `user@host:path` and local paths; mirrors the backend validation.
 */
export function parseCloneUrl(input: string): UrlKind | null {
  const url = input.trim();
  if (url === "" || url.startsWith("-") || /[\n\r\0]/.test(url)) return null;
  const scheme = /^([A-Za-z][A-Za-z0-9+.-]*):\/\/(.*)$/.exec(url);
  if (scheme) {
    const name = scheme[1].toLowerCase();
    const rest = scheme[2];
    const host = rest.split(/[/?]/)[0];
    if (name === "http" || name === "https") return host !== "" ? "https" : null;
    if (["ssh", "ssh+git", "git+ssh"].includes(name)) {
      return host !== "" && !host.startsWith("@") ? "ssh" : null;
    }
    if (name === "git") return host !== "" ? "git" : null;
    if (name === "file") return rest !== "" ? "file" : null;
    return null;
  }
  if (WIN_PATH.test(url)) return "local";
  if (url.includes("::")) return null;
  if (SCP_LIKE.test(url)) return "scp";
  return "local";
}

/** Folder name suggested for a clone source: `https://h/a/b.git` gives `b`. */
export function deriveFolderName(input: string): string {
  let url = input.trim().replace(/[\\/]+$/, "");
  url = url.replace(/\.git$/i, "");
  const last = url.split(/[\\/:]/).pop() ?? "";
  return last.replace(/[^A-Za-z0-9._ -]+/g, "-").replace(/^[-.]+|[-.]+$/g, "");
}

/** A single, normal path component. */
export function validFolderName(name: string): boolean {
  const n = name.trim();
  return (
    n !== "" &&
    n !== "." &&
    n !== ".." &&
    !/[\\/:*?"<>|\0]/.test(n) &&
    !n.endsWith(".") &&
    !n.startsWith("-")
  );
}

/** `parent/name` with forward slashes and no duplicated separators. */
export function joinPath(parent: string, name: string): string {
  return `${parent.trim().replace(/[\\/]+$/, "")}/${name.trim()}`;
}

/** Shallow depth field: empty is `null` (full history), otherwise a positive integer. */
export function parseDepth(text: string): number | null | "invalid" {
  const v = text.trim();
  if (v === "") return null;
  if (!/^\d+$/.test(v)) return "invalid";
  const n = Number(v);
  return n >= 1 && n <= 1_000_000 ? n : "invalid";
}

export interface CloneForm {
  url: string;
  parent: string;
  name: string;
  depth: string;
}

/** Problems of the form, as i18n-ready keys; empty when it can be submitted. */
export function cloneProblems(form: CloneForm): ("url" | "parent" | "name" | "depth")[] {
  const problems: ("url" | "parent" | "name" | "depth")[] = [];
  if (parseCloneUrl(form.url) === null) problems.push("url");
  if (form.parent.trim() === "") problems.push("parent");
  if (!validFolderName(form.name)) problems.push("name");
  if (parseDepth(form.depth) === "invalid") problems.push("depth");
  return problems;
}

/** Kind of a rejected `invoke` (`AppError`), or `null`. */
export function errorKind(error: unknown): string | null {
  if (error && typeof error === "object" && "kind" in error) {
    return String((error as { kind: unknown }).kind);
  }
  return null;
}

/** Friendly text for a failed clone; credentials come from the system git, never from GitPurr. */
export function cloneErrorMessage(kind: string | null, message: string): string {
  const lower = message.toLowerCase();
  if (kind === "auth") return t("clone.error.auth");
  if (kind === "secretStorage") return t("ops.error.keychain");
  if (kind === "timeout") return t("clone.error.timeout");
  if (
    lower.includes("repository not found") ||
    lower.includes("does not appear to be a git repository") ||
    lower.includes("does not exist") ||
    lower.includes("returned error: 404")
  ) {
    return t("clone.error.notFound");
  }
  if (
    lower.includes("could not resolve host") ||
    lower.includes("unable to access") ||
    lower.includes("connection refused") ||
    lower.includes("network is unreachable") ||
    lower.includes("timed out")
  ) {
    return t("clone.error.network");
  }
  if (lower.includes("remote branch") && lower.includes("not found")) {
    return t("clone.error.branch");
  }
  return t("clone.error.generic", { message });
}

export function loadParent(key: string, storage: Pick<Storage, "getItem"> | undefined): string {
  try {
    return storage?.getItem(key) ?? "";
  } catch {
    return "";
  }
}

export function saveParent(
  key: string,
  value: string,
  storage: Pick<Storage, "setItem"> | undefined,
): void {
  try {
    storage?.setItem(key, value);
  } catch {
    // Best-effort.
  }
}

/** Parent folder of a path (`/a/b/c` gives `/a/b`), for remembering the last folder used. */
export function parentOf(path: string): string {
  const clean = path.replace(/[\\/]+$/, "");
  const i = Math.max(clean.lastIndexOf("/"), clean.lastIndexOf("\\"));
  return i > 0 ? clean.slice(0, i) : clean;
}

/** Whether the new repository form can be submitted. */
export function newRepoReady(dir: string, branch: string): boolean {
  const b = branch.trim();
  return dir.trim() !== "" && b !== "" && !b.startsWith("-") && !/[\s~^:?*[\\]/.test(b);
}
