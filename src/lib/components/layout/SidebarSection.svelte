<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    title: string;
    count: number;
    children: Snippet;
    /** Tooltip of the optional "+" button in the header. */
    addLabel?: string;
    onadd?: () => void;
    /** Right click on the header. */
    oncontext?: (event: MouseEvent) => void;
    /** Extra buttons of the header, shown before the "+" button. */
    actions?: Snippet;
  }
  let { title, count, children, addLabel, onadd, oncontext, actions }: Props = $props();
  let collapsed = $state(false);
</script>

<section>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="head" oncontextmenu={oncontext}>
    <button class="header" aria-expanded={!collapsed} onclick={() => (collapsed = !collapsed)}>
      <span class="chevron" class:collapsed aria-hidden="true">▾</span>
      <span class="title">{title}</span>
      <span class="count">{count}</span>
    </button>
    {@render actions?.()}
    {#if onadd}
      <button class="add" title={addLabel} aria-label={addLabel} onclick={onadd}>+</button>
    {/if}
  </div>
  {#if !collapsed}
    <div class="body">{@render children()}</div>
  {/if}
</section>

<style>
  section {
    margin-top: 14px;
    padding-bottom: 2px;
  }
  .head {
    display: flex;
    align-items: center;
    background: var(--surface-3);
    border-top: 1px solid var(--border-strong);
    border-bottom: 1px solid var(--border-strong);
  }
  .body {
    padding-top: 3px;
  }
  .add {
    flex-shrink: 0;
    width: 22px;
    height: 22px;
    margin-right: 8px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 5px;
    background: transparent;
    color: var(--text-muted);
    font: inherit;
    font-size: calc(16px * var(--ui-scale, 1));
    line-height: 1;
    cursor: pointer;
  }
  .add:hover {
    background: var(--hover);
    border-color: var(--border-strong);
    color: var(--text);
  }
  .header {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: calc(var(--row-h, 26px) - 2px);
    padding: 5px 12px;
    border: none;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition:
      background 0.15s ease,
      color 0.15s ease;
  }
  .header:hover {
    background: var(--hover);
    color: var(--text);
  }
  .chevron {
    width: 10px;
    font-size: calc(10px * var(--ui-scale, 1));
    transition: transform 0.15s ease;
  }
  .chevron.collapsed {
    transform: rotate(-90deg);
  }
  .title {
    flex: 1;
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 700;
    letter-spacing: 0.12em;
    text-transform: uppercase;
  }
  .count {
    padding: 0 6px;
    border-radius: 8px;
    background: var(--surface-3);
    color: var(--text-muted);
    font-size: calc(10px * var(--ui-scale, 1));
    line-height: 16px;
  }
</style>
