<script lang="ts">
  import { i18n, t } from "#lib/i18n/index.ts";
  import type { CommitRow } from "#lib/api/graph.ts";
  import { rowMetrics } from "./rowheight.svelte";
  import { prefs } from "#lib/stores/prefs.svelte.ts";
  import { formatAbsolute, formatDate } from "./format";
  import { consumeDragClick } from "#lib/stores/dnd.svelte.ts";
  import { showContextMenu } from "#lib/stores/menuactions.ts";
  import { getGraph } from "#lib/stores/graph.svelte.ts";
  import RefPills from "./RefPills.svelte";

  interface Props {
    path: string;
    row: CommitRow | undefined;
    index: number;
    /** Offset in px from the top of the rows layer. */
    top: number;
    selected: boolean;
    match?: boolean;
    refWidth: number;
    now: number;
    onselect: (index: number, event?: MouseEvent) => void;
  }

  let { path, row, index, top, selected, match = false, refWidth, now, onselect }: Props = $props();
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  class="row"
  data-testid="graph-row"
  data-index={index}
  class:selected
  class:match
  class:placeholder={!row}
  style:top="{top}px"
  style:height="{rowMetrics.height}px"
  onclick={(e) => !consumeDragClick() && onselect(index, e)}
  oncontextmenu={(e) => {
    if (!row) return;
    // Right click selects the row; remember what was selected to offer a comparison.
    const compareBase = getGraph(path).selectedSha;
    onselect(index);
    showContextMenu(e, path, {
      type: "commit",
      sha: row.sha,
      summary: row.summary,
      isStash: row.isStash,
      isMerge: row.isMerge,
      compareBase,
    });
  }}
>
  {#if row}
    <div class="cell refs">
      <RefPills {path} refs={row.refs} color={row.graph.color} width={refWidth} />
    </div>
    <div class="cell graph"></div>
    <div class="cell message" class:dim={row.isMerge || row.isStash} title={row.summary}>
      {row.summary}
    </div>
    <div class="cell author" title="{row.authorName} <{row.authorEmail}>">{row.authorName}</div>
    <div class="cell date" title={formatAbsolute(row.authorTime, i18n.locale)}>
      {formatDate(row.authorTime, now, i18n.locale, t, prefs.dateFormat)}
    </div>
    {#if prefs.showSha}<div class="cell sha">{row.shortSha}</div>{/if}
  {:else}
    <div class="cell"></div>
    <div class="cell"></div>
    <div class="cell"><span class="bar"></span></div>
  {/if}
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
  .row.match {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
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
  .graph {
    padding: 0;
  }
  .message.dim {
    color: var(--text-muted);
  }
  .author,
  .date {
    color: var(--text-muted);
  }
  .sha {
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .bar {
    display: block;
    height: 10px;
    width: 60%;
    border-radius: 5px;
    background: var(--surface-2);
  }
</style>
