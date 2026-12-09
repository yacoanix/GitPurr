<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    label: string;
    hint?: string;
    children: Snippet;
  }
  let { label, hint, children }: Props = $props();
</script>

<div class="row">
  <div class="text">
    <span class="label">{label}</span>
    {#if hint}<span class="hint">{hint}</span>{/if}
  </div>
  <div class="control">{@render children()}</div>
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 9px 0;
    border-bottom: 1px solid var(--border);
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .text {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .hint {
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .control {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .control :global(select) {
    min-width: 170px;
    padding: 5px 8px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-1);
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .control :global(select:focus-visible),
  .control :global(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .control :global(input[type="checkbox"]),
  .control :global(input[type="range"]) {
    accent-color: var(--accent);
  }
  .control :global(input[type="checkbox"]) {
    width: 16px;
    height: 16px;
  }
</style>
