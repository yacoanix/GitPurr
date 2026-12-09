/** Visibility of the "clone" and "new repository" dialogs (rendered by `DialogHost`). */
export const repoDialogs = $state({ clone: false, newRepo: false });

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
