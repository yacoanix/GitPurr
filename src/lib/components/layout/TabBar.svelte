<script lang="ts">
  import { t } from "$lib/i18n";
  import {
    activate,
    closeOthers,
    closeTab,
    closeToRight,
    hideBrowser,
    moveTab,
    repos,
    showWelcome,
  } from "$lib/stores/repos.svelte";
  import { openMenuAt } from "$lib/stores/menu.svelte";
  import { runRepoAction } from "$lib/stores/menuactions";
  import { withHint } from "$lib/stores/shortcuts";
  import { dropIndex, tabMenu } from "./tabs";

  const DRAG_THRESHOLD = 5;

  let bar = $state<HTMLDivElement>();
  let draggingId = $state<string | null>(null);
  let swallowClick = false;

  function onContext(event: MouseEvent, id: string): void {
    const ids = repos.tabs.map((tab) => tab.id);
    openMenuAt(event, tabMenu(ids, id), (action) => {
      if (action === "close") closeTab(id);
      else if (action === "close-others") closeOthers(id);
      else if (action === "close-right") closeToRight(id);
      else void runRepoAction(id, action);
    });
  }

  /** Starts a potential drag; the tab only follows the pointer after a small movement. */
  function onPointerDown(event: PointerEvent, id: string): void {
    if (event.button !== 0 || (event.target as HTMLElement).closest(".close")) return;
    const startX = event.clientX;
    let active = false;

    const move = (e: PointerEvent) => {
      if (!active && Math.abs(e.clientX - startX) < DRAG_THRESHOLD) return;
      active = true;
      draggingId = id;
      const tabs = [...(bar?.querySelectorAll<HTMLElement>("[data-tab]") ?? [])];
      const others = tabs
        .filter((el) => el.dataset.tab !== id)
        .map((el) => {
          const r = el.getBoundingClientRect();
          return r.left + r.width / 2;
        });
      const target = dropIndex(others, e.clientX);
      if (repos.tabs.findIndex((tab) => tab.id === id) !== target) moveTab(id, target);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
      if (active) swallowClick = true;
      draggingId = null;
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
  }

  function onActivate(id: string): void {
    if (swallowClick) {
      swallowClick = false;
      return;
    }
    activate(id);
  }

  function onAuxClick(event: MouseEvent, id: string) {
    if (event.button === 1) {
      event.preventDefault();
      closeTab(id);
    }
  }
</script>

<div class="tabbar" role="tablist" bind:this={bar}>
  {#each repos.tabs as tab (tab.id)}
    {@const active = tab.id === repos.activeId && !repos.welcomeOpen && !repos.browserOpen}
    <div
      class="tab"
      class:active
      class:dragging={draggingId === tab.id}
      role="presentation"
      data-tab={tab.id}
      onauxclick={(e) => onAuxClick(e, tab.id)}
      onpointerdown={(e) => onPointerDown(e, tab.id)}
      oncontextmenu={(e) => onContext(e, tab.id)}
    >
      <button
        class="label"
        role="tab"
        aria-selected={active}
        title={tab.info.path}
        onclick={() => onActivate(tab.id)}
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
  {#if repos.browserOpen}
    <div class="tab active" role="presentation">
      <button class="label" role="tab" aria-selected="true">{t("remotes.title")}</button>
      <button
        class="close"
        onclick={hideBrowser}
        title={t("tabs.close")}
        aria-label={t("tabs.close")}
      >
        ×
      </button>
    </div>
  {/if}
  <button
    class="add"
    class:active={repos.welcomeOpen}
    onclick={showWelcome}
    title={withHint(t("tabs.new"), "newTab")}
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
    user-select: none;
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
  .tab.dragging {
    background: var(--surface-3);
    color: var(--text);
    box-shadow: var(--shadow);
    z-index: 1;
    cursor: grabbing;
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
    font-size: calc(13px * var(--ui-scale, 1));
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
    font-size: calc(15px * var(--ui-scale, 1));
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
    font-size: calc(18px * var(--ui-scale, 1));
    line-height: 1;
  }
  .add:hover,
  .add.active {
    background: var(--hover);
    color: var(--accent);
  }
</style>
