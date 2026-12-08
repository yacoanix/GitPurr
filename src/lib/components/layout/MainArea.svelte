<script lang="ts">
  import { t } from "$lib/i18n";
  import WelcomeScreen from "$lib/components/welcome/WelcomeScreen.svelte";
  import { activeTab, repos } from "$lib/stores/repos.svelte";

  const tab = $derived(activeTab());
</script>

<main class="main">
  {#if repos.tabs.length === 0 || repos.welcomeOpen || !tab}
    <WelcomeScreen />
  {:else}
    <div class="placeholder">
      <h1>{tab.info.name}</h1>
      <p>{t("detail.empty")}</p>
    </div>
  {/if}
</main>

<style>
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    background: var(--bg);
  }
  .placeholder {
    margin: auto;
    text-align: center;
  }
  h1 {
    margin: 0 0 6px;
    font-size: 20px;
    font-weight: 600;
  }
  p {
    margin: 0;
    color: var(--text-muted);
    font-size: 14px;
  }
</style>
