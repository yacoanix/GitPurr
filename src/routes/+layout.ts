// Tauri doesn't have a Node.js server to do proper SSR
// so we use adapter-static with a fallback to index.html to put the site in SPA mode
// See: https://svelte.dev/docs/kit/single-page-apps
// See: https://v2.tauri.app/start/frontend/sveltekit/ for more info
export const ssr = false;

// Visual review harness: the flag is replaced at build time, so without it the whole branch
// (and the mock layer it imports) is removed from the bundle.
export async function load(): Promise<void> {
  if (import.meta.env.VITE_GITPURR_MOCK === "1") {
    const { installMock } = await import("#lib/dev/mock/index.ts");
    installMock();
  }
}
