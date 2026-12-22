<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import {
    activate,
    closeOthers,
    closeTab,
    closeToRight,
    hideBrowser,
    hideWelcome,
    isWelcomeView,
    moveTab,
    repos,
    showWelcome,
  } from "#lib/stores/repos.svelte.ts";
  import { openMenuAt } from "#lib/stores/menu.svelte.ts";
  import { runRepoAction } from "#lib/stores/menuactions.ts";
  import { withHint } from "#lib/stores/shortcuts.ts";
  import { dropIndex, tabMenu } from "./tabs";

  const DRAG_THRESHOLD = 5;

  let bar = $state<HTMLDivElement>();
  let draggingId = $state<string | null>(null);
  let swallowClick = false;
  const startActive = $derived(isWelcomeView() && !repos.browserOpen);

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
        <svg class="repo-icon" viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
          <path
            d="M1.75 3.5h4l1.5 1.75h7v7.25a1 1 0 0 1-1 1h-11.5a1 1 0 0 1-1-1z"
            fill="none"
            stroke="currentColor"
            stroke-width="1.4"
            stroke-linejoin="round"
          />
        </svg>
        <span class="name">{tab.info.name}</span>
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
  {#if startActive}
    <div class="tab active" role="presentation" data-start-tab>
      <button class="label" role="tab" aria-selected="true" onclick={showWelcome}>
        <svg class="repo-icon" viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
          <path d="M8 3v10M3 8h10" fill="none" stroke="currentColor" stroke-width="1.6" />
        </svg>
        <span class="name">{t("tabs.start")}</span>
      </button>
      {#if repos.tabs.length > 0}
        <button
          class="close"
          onclick={hideWelcome}
          title={t("tabs.close")}
          aria-label={t("tabs.close")}
        >
          ×
        </button>
      {:else}
        <span class="close-gap"></span>
      {/if}
    </div>
  {/if}
  {#if repos.browserOpen}
    <div class="tab active" role="presentation">
      <button class="label" role="tab" aria-selected="true">
        <svg class="repo-icon" viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
          <path
            d="M1.75 3.5h4l1.5 1.75h7v7.25a1 1 0 0 1-1 1h-11.5a1 1 0 0 1-1-1z"
            fill="none"
            stroke="currentColor"
            stroke-width="1.4"
            stroke-linejoin="round"
          />
        </svg><span class="name">{t("remotes.title")}</span>
      </button>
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
    class:active={startActive}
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
    gap: 0;
    height: calc(var(--tab-h, 30px) + 8px);
    padding: 8px 8px 0;
    overflow-x: auto;
    overflow-y: hidden;
    background: var(--bar-tabs, var(--surface-1));
    border-bottom: 1px solid var(--border-strong);
  }
  .tab {
    user-select: none;
    position: relative;
    display: flex;
    flex-shrink: 0;
    align-items: center;
    max-width: 240px;
    height: var(--tab-h, 30px);
    margin-right: -1px;
    border: 1px solid var(--border-strong);
    border-bottom: none;
    border-radius: 8px 8px 0 0;
    background: var(--tab-idle, var(--surface-2));
    color: var(--text-muted);
    transition:
      background 0.15s ease,
      color 0.15s ease;
  }
  .tab.dragging {
    background: var(--surface-3);
    color: var(--text);
    box-shadow: var(--shadow);
    z-index: 2;
    cursor: grabbing;
  }
  .tab:hover {
    background: var(--tab-idle-hover, var(--hover));
    color: var(--text);
  }
  .tab.active {
    z-index: 1;
    /* Taller by the bar's border so it merges with the content below. */
    height: calc(var(--tab-h, 30px) + 1px);
    margin-bottom: -1px;
    background: var(--bg);
    color: var(--text);
    font-weight: 700;
  }
  .tab.active::before {
    content: "";
    position: absolute;
    top: -1px;
    left: -1px;
    right: -1px;
    height: 3px;
    border-radius: 8px 8px 0 0;
    background: var(--accent);
  }
  .label {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 4px 0 12px;
    height: 100%;
    border: none;
    background: transparent;
    color: inherit;
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    font-weight: inherit;
    text-align: left;
    white-space: nowrap;
    cursor: pointer;
  }
  .close-gap {
    width: 8px;
    flex-shrink: 0;
  }
  .repo-icon {
    flex-shrink: 0;
    color: var(--text-faint);
  }
  .tab.active .repo-icon {
    color: var(--accent);
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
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
    width: 22px;
    height: 22px;
    margin-right: 8px;
    border-radius: 4px;
    font-size: calc(16px * var(--ui-scale, 1));
    line-height: 1;
    opacity: 0.55;
  }
  .tab:hover .close,
  .tab.active .close,
  .close:focus-visible {
    opacity: 1;
  }
  .close:hover {
    background: var(--surface-3);
    color: var(--text);
  }
  .add {
    width: calc(var(--tab-h, 30px) - 6px);
    height: calc(var(--tab-h, 30px) - 6px);
    margin: 0 0 3px 6px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--tab-idle, transparent);
    font-size: calc(18px * var(--ui-scale, 1));
    line-height: 1;
  }
  .add:hover,
  .add.active {
    background: var(--tab-idle-hover, var(--hover));
    border-color: var(--accent);
    color: var(--accent);
  }
</style>
