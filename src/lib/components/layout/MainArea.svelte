<script lang="ts">
  import WelcomeScreen from "#lib/components/welcome/WelcomeScreen.svelte";
  import RepositoriesView from "#lib/components/remotes/RepositoriesView.svelte";
  import GraphView from "#lib/components/graph/GraphView.svelte";
  import DiffView from "#lib/components/diff/DiffView.svelte";
  import ConflictView from "#lib/components/diff/ConflictView.svelte";
  import HistoryView from "#lib/components/diff/HistoryView.svelte";
  import FilePicker from "#lib/components/diff/FilePicker.svelte";
  import BlameView from "#lib/components/diff/BlameView.svelte";
  import OperationBanner from "./OperationBanner.svelte";
  import IdentityBanner from "./IdentityBanner.svelte";
  import { pruneIdentity } from "#lib/stores/identity.svelte.ts";
  import { getRepoOps, pruneOps } from "#lib/stores/ops.svelte.ts";
  import { getDetail, pruneDetails } from "#lib/stores/detail.svelte.ts";
  import { getGraph, pruneGraphs } from "#lib/stores/graph.svelte.ts";
  import { getHistory, pruneHistories } from "#lib/stores/history.svelte.ts";
  import { pruneCommits } from "#lib/stores/commit.svelte.ts";
  import { pruneExtras } from "#lib/stores/extras.svelte.ts";
  import { prunePullRequests } from "#lib/stores/pullrequests.svelte.ts";
  import { getRepoStatus, pruneStatuses } from "#lib/stores/status.svelte.ts";
  import { pruneSearches } from "#lib/stores/search.svelte.ts";
  import { activeTab, repos } from "#lib/stores/repos.svelte.ts";

  const tab = $derived(activeTab());

  $effect(() => {
    const open = repos.tabs.map((tb) => tb.id);
    pruneGraphs(open);
    pruneDetails(open);
    pruneHistories(open);
    pruneSearches(open);
    pruneStatuses(open);
    pruneCommits(open);
    pruneIdentity(open);
    pruneOps(open);
    pruneExtras(open);
    prunePullRequests(open);
  });

  const diffOpen = $derived(
    tab ? getDetail(tab.id).diffOpen || getRepoStatus(tab.id).diffOpen : false,
  );

  const conflictOpen = $derived(tab ? getRepoOps(tab.id).conflictFile !== null : false);

  const historyMode = $derived(tab ? getHistory(tab.id).mode : null);

  // The working diff and the conflict view only make sense while the WIP row is selected.
  $effect(() => {
    if (tab && !getGraph(tab.id).wipSelected) {
      getRepoStatus(tab.id).closeDiff();
      getRepoOps(tab.id).closeConflict();
    }
  });
</script>

<main class="main">
  {#if repos.browserOpen}
    <RepositoriesView />
  {:else if repos.tabs.length === 0 || repos.welcomeOpen || !tab}
    <WelcomeScreen />
  {:else}
    {#key tab.id}
      <div class="col">
        <OperationBanner path={tab.id} />
        <IdentityBanner path={tab.id} />
        <div class="stack">
          <div class="layer" class:hidden={diffOpen || conflictOpen || historyMode !== null}>
            <GraphView path={tab.id} />
          </div>
          {#if historyMode === "pick"}
            <FilePicker path={tab.id} />
          {:else if historyMode === "history"}
            <HistoryView path={tab.id} />
          {:else if historyMode === "blame"}
            <BlameView path={tab.id} />
          {:else if conflictOpen}
            <ConflictView path={tab.id} />
          {:else if diffOpen}
            <DiffView path={tab.id} />
          {/if}
        </div>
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
  .col {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .stack {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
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
