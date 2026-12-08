<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    title: string;
    count: number;
    children: Snippet;
  }
  let { title, count, children }: Props = $props();
  let collapsed = $state(false);
</script>

<section>
  <button class="header" aria-expanded={!collapsed} onclick={() => (collapsed = !collapsed)}>
    <span class="chevron" class:collapsed aria-hidden="true">▾</span>
    <span class="title">{title}</span>
    <span class="count">{count}</span>
  </button>
  {#if !collapsed}
    <div class="body">{@render children()}</div>
  {/if}
</section>

<style>
  section {
    margin-bottom: 4px;
  }
  .header {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 6px 12px;
    border: none;
    background: transparent;
    color: var(--text-muted);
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
    font-size: 10px;
    transition: transform 0.15s ease;
  }
  .chevron.collapsed {
    transform: rotate(-90deg);
  }
  .title {
    flex: 1;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .count {
    padding: 0 6px;
    border-radius: 8px;
    background: var(--surface-3);
    font-size: 10px;
    line-height: 16px;
  }
</style>
