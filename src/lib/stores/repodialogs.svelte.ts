/** What the "new remote repository" dialog is for. */
export type RemoteRepoRequest =
  | { mode: "create" }
  /** Creates the repository on a provider and pushes the open repository to it. */
  | { mode: "publish"; path: string; name: string };

interface RepoDialogs {
  clone: boolean;
  newRepo: boolean;
  remoteRepo: RemoteRepoRequest | null;
}

/** Visibility of the repository dialogs (rendered by `DialogHost`). */
export const repoDialogs: RepoDialogs = $state({ clone: false, newRepo: false, remoteRepo: null });

export function openClone(): void {
  repoDialogs.newRepo = false;
  repoDialogs.clone = true;
}

export function closeClone(): void {
  repoDialogs.clone = false;
}

export function openNewRepo(): void {
  repoDialogs.clone = false;
  repoDialogs.newRepo = true;
}

export function closeNewRepo(): void {
  repoDialogs.newRepo = false;
}

/** Opens the dialog that creates a repository on a hosting account. */
export function openCreateRemoteRepo(): void {
  repoDialogs.remoteRepo = { mode: "create" };
}

/** Opens the dialog that publishes the repository at `path` to a hosting account. */
export function openPublish(path: string, name: string): void {
  repoDialogs.remoteRepo = { mode: "publish", path, name };
}

export function closeRemoteRepo(): void {
  repoDialogs.remoteRepo = null;
}
