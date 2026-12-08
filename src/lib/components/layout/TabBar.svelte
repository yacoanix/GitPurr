<script lang="ts">
  import { t } from "$lib/i18n";
  import { activate, closeTab, repos, showWelcome } from "$lib/stores/repos.svelte";

  function onAuxClick(event: MouseEvent, id: string) {
    if (event.button === 1) {
      event.preventDefault();
      closeTab(id);
    }
  }
</script>

<div class="tabbar" role="tablist">
  {#each repos.tabs as tab (tab.id)}
    {@const active = tab.id === repos.activeId && !repos.welcomeOpen}
    <div class="tab" class:active role="presentation" onauxclick={(e) => onAuxClick(e, tab.id)}>
      <button
        class="label"
        role="tab"
        aria-selected={active}
        title={tab.info.path}
        onclick={() => activate(tab.id)}
      >
        {tab.info.name}
      </button>
      <button
        class="close"
        onclick={() => closeTab(tab.id)}
        title={t("tabs.close")}
        aria-label={t("tabs.close")}
      >
        ×
      </button>
    </div>
  {/each}
  <button
    class="add"
    class:active={repos.welcomeOpen}
    onclick={showWelcome}
    title={t("tabs.new")}
    aria-label={t("tabs.new")}
  >
    +
  </button>
</div>

<style>
  .tabbar {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 34px;
    padding: 0 8px;
    overflow-x: auto;
    background: var(--surface-1);
    border-bottom: 1px solid var(--border);
  }
  .tab {
    position: relative;
    display: flex;
    align-items: center;
    max-width: 220px;
    height: 30px;
    border-radius: 6px 6px 0 0;
    border-bottom: 2px solid transparent;
    color: var(--text-muted);
    transition:
      background 0.15s ease,
      color 0.15s ease;
  }
  .tab:hover {
    background: var(--hover);
    color: var(--text);
  }
  .tab.active {
    background: var(--bg);
    color: var(--text);
    border-bottom-color: var(--accent);
  }
  .label {
    flex: 1;
    min-width: 0;
    padding: 0 4px 0 12px;
    height: 100%;
    border: none;
    background: transparent;
    color: inherit;
    font: inherit;
    font-size: 13px;
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: pointer;
  }
  .close,
  .add {
    flex-shrink: 0;
    border: none;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
    transition:
      background 0.15s ease,
      color 0.15s ease,
      opacity 0.15s ease;
  }
  .close {
    width: 20px;
    height: 20px;
    margin-right: 6px;
    border-radius: 4px;
    font-size: 15px;
    line-height: 1;
    opacity: 0.5;
  }
  .tab:hover .close,
  .tab.active .close {
    opacity: 1;
  }
  .close:hover {
    background: var(--surface-3);
    color: var(--text);
  }
  .add {
    width: 28px;
    height: 28px;
    margin-bottom: 1px;
    border-radius: 6px;
    font-size: 18px;
    line-height: 1;
  }
  .add:hover,
  .add.active {
    background: var(--hover);
    color: var(--accent);
  }
</style>
