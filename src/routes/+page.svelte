<script lang="ts">
  import "$lib/themes/dark.css";
  import "$lib/themes/light.css";
  import { onMount } from "svelte";
  import { initTheme } from "$lib/themes/theme.svelte";
  import { i18n, setLocale } from "$lib/i18n";
  import { prefs } from "$lib/stores/prefs.svelte";
  import Toolbar from "$lib/components/layout/Toolbar.svelte";
  import Sidebar from "$lib/components/layout/Sidebar.svelte";
  import MainArea from "$lib/components/layout/MainArea.svelte";
  import DetailPanel from "$lib/components/layout/DetailPanel.svelte";
  import TabBar from "$lib/components/layout/TabBar.svelte";
  import Toast from "$lib/components/common/Toast.svelte";
  import DialogHost from "$lib/components/common/DialogHost.svelte";
  import DropOverlay from "$lib/components/common/DropOverlay.svelte";
  import {
    dismissError,
    openLaunchPaths,
    openPaths,
    repos,
    restoreTabs,
  } from "$lib/stores/repos.svelte";
  import { onOpenPaths } from "$lib/api/repo";
  import { initRepoEvents } from "$lib/stores/watch";
  import StatusBar from "$lib/components/layout/StatusBar.svelte";

  onMount(() => {
    initTheme();
    setLocale(prefs.locale ?? i18n.locale);
    void restoreTabs().then(openLaunchPaths);
    const stopEvents = initRepoEvents();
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
      unlistenPaths?.();
      stopEvents();
    };
  });
</script>

<div class="app">
  <Toolbar />
  <TabBar />
  <div class="body">
    <Sidebar />
    <MainArea />
    <DetailPanel />
  </div>
  <StatusBar />
</div>
<Toast message={repos.error} ondismiss={dismissError} />
<DropOverlay />
<DialogHost />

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
    font-size: 14px;
    -webkit-font-smoothing: antialiased;
    transition:
      background 0.2s ease,
      color 0.2s ease;
  }
  :global(*) {
    box-sizing: border-box;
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
