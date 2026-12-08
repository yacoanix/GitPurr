<script lang="ts">
  import WelcomeScreen from "$lib/components/welcome/WelcomeScreen.svelte";
  import GraphView from "$lib/components/graph/GraphView.svelte";
  import DiffView from "$lib/components/diff/DiffView.svelte";
  import { getDetail, pruneDetails } from "$lib/stores/detail.svelte";
  import { pruneGraphs } from "$lib/stores/graph.svelte";
  import { pruneSearches } from "$lib/stores/search.svelte";
  import { activeTab, repos } from "$lib/stores/repos.svelte";

  const tab = $derived(activeTab());

  $effect(() => {
    const open = repos.tabs.map((tb) => tb.id);
    pruneGraphs(open);
    pruneDetails(open);
    pruneSearches(open);
  });
</script>

<main class="main">
  {#if repos.tabs.length === 0 || repos.welcomeOpen || !tab}
    <WelcomeScreen />
  {:else}
    {#key tab.id}
      <div class="stack">
        <div class="layer" class:hidden={getDetail(tab.id).diffOpen}>
          <GraphView path={tab.id} />
        </div>
        {#if getDetail(tab.id).diffOpen}
          <DiffView path={tab.id} />
        {/if}
      </div>
    {/key}
  {/if}
</main>

<style>
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    background: var(--bg);
  }
  .stack {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
  }
  .layer {
    position: absolute;
    inset: 0;
    display: flex;
  }
  /* Hidden but laid out, so the graph keeps its scroll offset and selection. */
  .layer.hidden {
    visibility: hidden;
    pointer-events: none;
  }
</style>
