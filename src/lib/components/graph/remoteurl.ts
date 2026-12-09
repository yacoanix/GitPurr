export type WebHost = "github" | "gitlab" | "bitbucket";

export interface WebLink {
  host: WebHost;
  /** Repository page, e.g. `https://github.com/owner/repo`. */
  repoUrl: string;
}

const HOSTS: Record<string, WebHost> = {
  "github.com": "github",
  "gitlab.com": "gitlab",
  "bitbucket.org": "bitbucket",
};

/** Splits a git remote URL (https, ssh:// or scp-like) into host and repository path. */
function splitRemote(url: string): { host: string; path: string } | null {
  const text = url.trim();
  const schemed = /^(?:https?|ssh|git|git\+ssh):\/\/(?:[^@/]+@)?([^/:]+)(?::\d+)?\/(.+)$/i.exec(
    text,
  );
  const scp = text.includes("://") ? null : /^(?:[^@/\s]+@)?([^:/\s]+):(.+)$/.exec(text);
  const match = schemed ?? scp;
  if (!match) return null;
  const path = match[2]
    .replace(/^\/+/, "")
    .replace(/\/+$/, "")
    .replace(/\.git$/i, "");
  if (path.split("/").filter(Boolean).length < 2) return null;
  return { host: match[1].toLowerCase().replace(/^www\./, ""), path };
}

/** Web page of a repository on a known host (GitHub, GitLab, Bitbucket); `null` otherwise. */
export function repoWebLink(remoteUrl: string): WebLink | null {
  const parts = splitRemote(remoteUrl);
  if (!parts) return null;
  const host = HOSTS[parts.host];
  if (!host) return null;
  return { host, repoUrl: `https://${parts.host}/${parts.path}` };
}

/** Link to a commit on the hosting service, or `null` for unknown hosts. */
export function commitWebLink(
  remoteUrl: string,
  sha: string,
): { host: WebHost; url: string } | null {
  const repo = repoWebLink(remoteUrl);
  if (!repo) return null;
  const path = {
    github: `/commit/${sha}`,
    gitlab: `/-/commit/${sha}`,
    bitbucket: `/commits/${sha}`,
  }[repo.host];
  return { host: repo.host, url: repo.repoUrl + path };
}

/** The remote used for "Open on ...": `origin`, else the first one. */
export function preferredRemoteUrl(remotes: { name: string; fetchUrl: string }[]): string | null {
  const remote = remotes.find((r) => r.name === "origin") ?? remotes[0];
  return remote?.fetchUrl || null;
}
