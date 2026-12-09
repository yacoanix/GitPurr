<script lang="ts">
  import { tick } from "svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import { clampToViewport, stepIndex, type MenuItem } from "./menu";

  interface Props {
    items: MenuItem[];
    x: number;
    y: number;
    onselect: (id: string) => void;
    onclose: () => void;
    /** Internal: render as a submenu positioned next to its parent. */
    submenu?: boolean;
  }

  let { items, x, y, onselect, onclose, submenu = false }: Props = $props();

  let el = $state<HTMLDivElement>();
  let pos = $state({ x: 0, y: 0 });
  let active = $state(-1);
  let openChild = $state(-1);
  let childPos = $state({ x: 0, y: 0 });

  // Place the menu once it is measured, so it never overflows the window.
  $effect(() => {
    pos = { x, y };
    void tick().then(() => {
      if (!el) return;
      const r = el.getBoundingClientRect();
      pos = clampToViewport(x, y, r.width, r.height, window.innerWidth, window.innerHeight);
    });
  });

  $effect(() => {
    if (!submenu) el?.focus({ preventScroll: true });
  });

  function trigger(index: number): void {
    const item = items[index];
    if (!item || item.disabled) return;
    if (item.children) {
      openSubmenu(index);
      return;
    }
    onselect(item.id);
    onclose();
  }

  function openSubmenu(index: number): void {
    const row = el?.querySelectorAll<HTMLElement>('[role="menuitem"]')[index];
    if (!row) return;
    const r = row.getBoundingClientRect();
    const flip = r.right + 200 > window.innerWidth;
    childPos = { x: flip ? r.left - 196 : r.right - 2, y: r.top - 4 };
    openChild = index;
  }

  function hover(index: number): void {
    if (items[index].disabled) return;
    active = index;
    if (items[index].children) openSubmenu(index);
    else openChild = -1;
  }

  function onKeydown(event: KeyboardEvent): void {
    if (submenu) return;
    switch (event.key) {
      case "Escape":
        event.preventDefault();
        event.stopPropagation();
        if (openChild >= 0) openChild = -1;
        else onclose();
        break;
      case "ArrowDown":
      case "ArrowUp":
        event.preventDefault();
        openChild = -1;
        active = stepIndex(items, active, event.key === "ArrowDown" ? 1 : -1);
        break;
      case "Home":
        event.preventDefault();
        active = stepIndex(items, items.length - 1, 1);
        break;
      case "End":
        event.preventDefault();
        active = stepIndex(items, 0, -1);
        break;
      case "ArrowRight":
        if (active >= 0 && items[active].children) {
          event.preventDefault();
          openSubmenu(active);
        }
        break;
      case "ArrowLeft":
        openChild = -1;
        break;
      case "Enter":
      case " ":
        event.preventDefault();
        if (active >= 0) trigger(active);
        break;
      case "Tab":
        event.preventDefault();
        break;
    }
  }

  function onWindowPointerDown(event: PointerEvent): void {
    if (submenu) return;
    const target = event.target as Node | null;
    if (target && el?.contains(target)) return;
    // Clicks inside a submenu (rendered as a child element) are inside `el` too.
    onclose();
  }
</script>

<svelte:window
  onpointerdown={onWindowPointerDown}
  onblur={() => !submenu && onclose()}
  onresize={() => !submenu && onclose()}
/>

<div
  bind:this={el}
  class="menu"
  class:submenu
  role="menu"
  tabindex="-1"
  style:left="{submenu ? x : pos.x}px"
  style:top="{submenu ? y : pos.y}px"
  onkeydown={onKeydown}
  oncontextmenu={(e) => e.preventDefault()}
>
  {#each items as item, i (item.id)}
    {#if item.separator && i > 0}<div class="sep" role="separator"></div>{/if}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      class="item"
      class:active={active === i}
      class:disabled={item.disabled}
      class:danger={item.danger}
      role="menuitem"
      tabindex="-1"
      aria-disabled={item.disabled || undefined}
      aria-haspopup={item.children ? "menu" : undefined}
      onclick={() => trigger(i)}
      onpointerenter={() => hover(i)}
    >
      <span class="label">{item.label}</span>
      {#if item.hint}<span class="hint">{item.hint}</span>{/if}
      {#if item.children}<span class="arrow" aria-hidden="true">▸</span>{/if}
    </div>
    {#if item.children && openChild === i}
      <ContextMenu
        submenu
        items={item.children}
        x={childPos.x}
        y={childPos.y}
        {onselect}
        {onclose}
      />
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    z-index: 300;
    min-width: 190px;
    max-width: 360px;
    padding: 4px;
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
    font-size: calc(13px * var(--ui-scale, 1));
    outline: none;
  }
  .menu.submenu {
    z-index: 301;
  }
  .item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 5px 10px;
    border-radius: 5px;
    color: var(--text);
    cursor: default;
    user-select: none;
  }
  .label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint {
    flex-shrink: 0;
    margin-left: auto;
    color: var(--text-faint);
    font-size: calc(11px * var(--ui-scale, 1));
  }
  .item.active:not(.disabled) {
    background: var(--hover);
    color: var(--accent);
  }
  .item.danger {
    color: var(--status-deleted);
  }
  .item.danger.active:not(.disabled) {
    color: var(--status-deleted);
    background: color-mix(in srgb, var(--status-deleted) 16%, transparent);
  }
  .item.disabled {
    color: var(--text-faint);
    opacity: 0.6;
  }
  .arrow {
    color: var(--text-muted);
    font-size: calc(11px * var(--ui-scale, 1));
  }
  .sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--border);
  }
</style>
