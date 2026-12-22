<script lang="ts">
  import { drag } from "#lib/stores/dnd.svelte.ts";
</script>

{#if drag.active && drag.source}
  <div class="ghost" style:left="{drag.x + 14}px" style:top="{drag.y + 10}px" aria-hidden="true">
    {drag.source.name}
  </div>
{/if}

<style>
  .ghost {
    position: fixed;
    z-index: 400;
    max-width: 260px;
    padding: 2px 10px;
    overflow: hidden;
    border: 1px solid var(--accent);
    border-radius: 10px;
    background: color-mix(in srgb, var(--accent) 22%, var(--surface-2));
    box-shadow: var(--shadow);
    color: var(--text);
    font-size: calc(11px * var(--ui-scale, 1));
    line-height: 18px;
    text-overflow: ellipsis;
    white-space: nowrap;
    pointer-events: none;
  }
  :global(body.dragging-branch) {
    user-select: none;
    cursor: grabbing;
  }
</style>
