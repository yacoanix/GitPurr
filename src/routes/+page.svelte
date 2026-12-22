<script lang="ts">
  import "#lib/themes/dark.css";
  import "#lib/themes/light.css";
  import { onMount } from "svelte";
  import { initTheme } from "#lib/themes/theme.svelte.ts";
  import { i18n, setLocale } from "#lib/i18n/index.ts";
  import { prefs } from "#lib/stores/prefs.svelte.ts";
  import Toolbar from "#lib/components/layout/Toolbar.svelte";
  import Sidebar from "#lib/components/layout/Sidebar.svelte";
  import MainArea from "#lib/components/layout/MainArea.svelte";
  import DetailPanel from "#lib/components/layout/DetailPanel.svelte";
  import TabBar from "#lib/components/layout/TabBar.svelte";
  import Toast from "#lib/components/common/Toast.svelte";
  import DialogHost from "#lib/components/common/DialogHost.svelte";
  import DropOverlay from "#lib/components/common/DropOverlay.svelte";
  import Splash from "#lib/components/common/Splash.svelte";
  import { awaitStartup, SPLASH_FADE_MS } from "#lib/stores/startup.ts";
  import { showAppWindow } from "#lib/api/window.ts";
  import {
    dismissError,
    openLaunchPaths,
    openPaths,
    repos,
    restoreTabs,
  } from "#lib/stores/repos.svelte.ts";
  import { onOpenPaths } from "#lib/api/repo.ts";
  import { initRepoEvents } from "#lib/stores/watch.ts";
  import StatusBar from "#lib/components/layout/StatusBar.svelte";
  import UpdateBanner from "#lib/components/common/UpdateBanner.svelte";
  import GitOutdatedBanner from "#lib/components/common/GitOutdatedBanner.svelte";
  import { firstRun, runStartupChecks } from "#lib/stores/firstrun.svelte.ts";
  import { showOutdatedWarning } from "#lib/stores/firstrun.ts";
  import DuplicateInstallBanner from "#lib/components/common/DuplicateInstallBanner.svelte";
  import { checkOtherInstalls } from "#lib/stores/installs.svelte.ts";
  import { scheduleStartupCheck } from "#lib/stores/updater.svelte.ts";
  import { handleKeydown } from "#lib/stores/appactions.ts";
  import { activeTab, isWelcomeView } from "#lib/stores/repos.svelte.ts";
  import { getHistory } from "#lib/stores/history.svelte.ts";
  import { installErrorForwarding } from "#lib/diagnostics.ts";

  const welcome = $derived(isWelcomeView());
  const tab = $derived(activeTab());
  // The file history lists author, date and summary itself, so the details panel (which would
  // keep showing the graph selection) gives its space to the diff.
  const historyOpen = $derived(tab ? getHistory(tab.id).mode === "history" : false);

  // The splash covers the app until the theme, git checks and restored tabs are in place.
  let ready = $state(false);
  let splashVisible = $state(true);

  onMount(() => {
    const stopErrorForwarding = installErrorForwarding();
    initTheme();
    setLocale(prefs.locale ?? i18n.locale);
    // The Svelte splash is painted now: drop the static one from app.html, show the window.
    requestAnimationFrame(() => {
      document.getElementById("gp-splash")?.remove();
      void showAppWindow();
    });
    void awaitStartup([
      runStartupChecks(),
      checkOtherInstalls(),
      restoreTabs().then(openLaunchPaths),
    ]).then(() => {
      ready = true;
      setTimeout(() => (splashVisible = false), SPLASH_FADE_MS);
    });
    const stopEvents = initRepoEvents();
    const cancelUpdateCheck = scheduleStartupCheck(import.meta.env.DEV);
    let unlistenPaths: (() => void) | undefined;
    let disposed = false;
    onOpenPaths((paths) => void openPaths(paths))
      .then((fn) => {
        if (disposed) fn();
        else unlistenPaths = fn;
      })
      .catch(() => {
        // Not running inside Tauri: no second-instance events.
      });
    return () => {
      disposed = true;
      stopErrorForwarding();
      unlistenPaths?.();
      stopEvents();
      cancelUpdateCheck();
    };
  });
</script>

<svelte:window onkeydown={handleKeydown} />

{#if ready}
  <div class="app">
    <Toolbar />
    <TabBar />
    {#if !firstRun.blocking && showOutdatedWarning(firstRun.check, firstRun.outdatedDismissed)}
      <GitOutdatedBanner />
    {/if}
    <div class="body">
      {#if !welcome}<Sidebar />{/if}
      <MainArea />
      {#if !welcome && !historyOpen}<DetailPanel />{/if}
    </div>
    <DuplicateInstallBanner />
    <UpdateBanner />
    <StatusBar />
  </div>
  <Toast message={repos.error} ondismiss={dismissError} />
  <DropOverlay />
  <DialogHost />
{/if}
{#if splashVisible}<Splash leaving={ready} />{/if}

<style>
  :global(html, body) {
    margin: 0;
    height: 100%;
    background: var(--bg);
    color: var(--text);
    font-family:
      Inter,
      system-ui,
      -apple-system,
      "Segoe UI",
      Roboto,
      sans-serif;
    font-size: var(--ui-font-size, 14px);
    -webkit-font-smoothing: antialiased;
    transition:
      background 0.2s ease,
      color 0.2s ease;
  }
  :global(*) {
    box-sizing: border-box;
  }
  :global(:root) {
    --ui-scale: 1;
    /* Comfortable density (default); compact overrides below. */
    --toolbar-h: 56px;
    --ctl-h: 36px;
    --tab-h: 38px;
    --head-h: 40px;
    --row-h: 32px;
    --status-h: 28px;
  }
  :global(:root[data-density="compact"]) {
    --toolbar-h: 48px;
    --ctl-h: 30px;
    --tab-h: 30px;
    --head-h: 32px;
    --row-h: 26px;
    --status-h: 24px;
  }
  @keyframes -global-gp-dialog-in {
    from {
      opacity: 0;
      transform: scale(0.96);
    }
  }
  @keyframes -global-gp-fade-in {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    :global(*),
    :global(*::before),
    :global(*::after) {
      animation-duration: 0.01ms !important;
      animation-iteration-count: 1 !important;
      transition-duration: 0.01ms !important;
      scroll-behavior: auto !important;
    }
  }
  .app {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
  }
</style>
