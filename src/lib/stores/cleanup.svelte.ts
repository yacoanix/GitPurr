/** Repository whose "clean up branches" dialog is open (rendered by `DialogHost.svelte`). */
export const cleanupUi: { path: string | null } = $state({ path: null });

export function openCleanup(path: string): void {
  cleanupUi.path = path;
}

export function closeCleanup(): void {
  cleanupUi.path = null;
}
