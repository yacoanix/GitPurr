<script lang="ts">
  import WelcomeScreen from "$lib/components/welcome/WelcomeScreen.svelte";
  import GraphView from "$lib/components/graph/GraphView.svelte";
  import { pruneGraphs } from "$lib/stores/graph.svelte";
  import { activeTab, repos } from "$lib/stores/repos.svelte";

  const tab = $derived(activeTab());

  $effect(() => {
    pruneGraphs(repos.tabs.map((tb) => tb.id));
  });
</script>

<main class="main">
  {#if repos.tabs.length === 0 || repos.welcomeOpen || !tab}
    <WelcomeScreen />
  {:else}
    {#key tab.id}
      <GraphView path={tab.id} />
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
</style>
