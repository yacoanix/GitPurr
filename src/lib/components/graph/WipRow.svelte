<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import { rowMetrics } from "./rowheight.svelte";
  import { wipMessage } from "./wip";

  interface Props {
    /** Offset in px from the top of the rows layer. */
    top: number;
    selected: boolean;
    count: number;
    /** Commit summary typed so far. */
    draft: string;
    onselect: () => void;
  }

  let { top, selected, count, draft, onselect }: Props = $props();

  const message = $derived(wipMessage(draft, count, t));
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  class="row"
  data-testid="wip-row"
  class:selected
  style:top="{top}px"
  style:height="{rowMetrics.height}px"
  onclick={onselect}
>
  <div class="cell refs"><span class="pill">// WIP</span></div>
  <div class="cell"></div>
  <div class="cell message" class:draft={draft.trim() !== ""} title={message}>{message}</div>
  <div class="cell"></div>
  <div class="cell"></div>
  <div class="cell"></div>
</div>

<style>
  .row {
    position: absolute;
    left: 0;
    right: 0;
    display: grid;
    grid-template-columns: var(--grid-columns);
    align-items: center;
    cursor: default;
  }
  .row:hover {
    background: var(--hover);
  }
  .row.selected {
    background: var(--surface-3);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .cell {
    min-width: 0;
    padding: 0 8px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .refs {
    padding-right: 4px;
  }
  .pill {
    display: inline-block;
    padding: 1px 8px;
    border: 1px dashed var(--accent);
    border-radius: 10px;
    color: var(--accent);
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
  }
  .message {
    color: var(--text-muted);
    font-style: italic;
  }
  .message.draft {
    color: var(--text);
    font-style: normal;
  }
</style>
