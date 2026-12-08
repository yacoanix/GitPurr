<script lang="ts">
  import { t } from "$lib/i18n";
  import type { RefLabel } from "$lib/api/graph";
  import { fitPills, groupRefs } from "./refs";

  interface Props {
    refs: RefLabel[];
    /** Lane color index of the commit. */
    color: number;
    width: number;
  }

  let { refs, color, width }: Props = $props();

  const pills = $derived(groupRefs(refs));
  const fit = $derived(fitPills(pills, width - 12));
  const hiddenTitle = $derived(fit.hidden.map((p) => p.title).join("\n"));
</script>

{#if pills.length > 0}
  <div class="pills" style:--c="var(--lane-{color % 8})">
    {#each fit.shown as pill (pill.key)}
      <span class="pill" class:current={pill.current} class:stash={pill.stash} title={pill.title}>
        {#if pill.tag}
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path
              d="M2 2h5.6l6.4 6.4-5.6 5.6L2 7.6z M5 4.5a.9.9 0 1 0 0 1.8.9.9 0 0 0 0-1.8z"
              fill="none"
              stroke="currentColor"
              stroke-width="1.4"
              stroke-linejoin="round"
              fill-rule="evenodd"
            />
          </svg>
        {:else if pill.head}
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="8" cy="8" r="3" fill="currentColor" />
          </svg>
        {/if}
        {#if pill.local}
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path
              d="M5 3v10M5 9c0-3 6-1 6-5"
              fill="none"
              stroke="currentColor"
              stroke-width="1.5"
              stroke-linecap="round"
            /><circle cx="5" cy="3" r="1.5" fill="currentColor" /><circle
              cx="11"
              cy="4"
              r="1.5"
              fill="currentColor"
            /><circle cx="5" cy="13" r="1.5" fill="currentColor" />
          </svg>
        {/if}
        {#if pill.remote}
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path
              d="M4.5 12a3 3 0 0 1-.3-6 4 4 0 0 1 7.6 1A2.6 2.6 0 0 1 11.5 12z"
              fill="none"
              stroke="currentColor"
              stroke-width="1.4"
              stroke-linejoin="round"
            />
          </svg>
        {/if}
        <span class="label">{pill.label}</span>
        {#if pill.current}<span class="check" aria-label={t("graph.current")}>✓</span>{/if}
      </span>
    {/each}
    {#if fit.hidden.length > 0}
      <span class="more" title={hiddenTitle}>+{fit.hidden.length}</span>
    {/if}
  </div>
{/if}

<style>
  .pills {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    overflow: hidden;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    height: 20px;
    padding: 0 7px;
    border: 1px solid var(--c);
    border-radius: 10px;
    background: color-mix(in srgb, var(--c) 20%, transparent);
    color: var(--text);
    font-size: 11px;
    line-height: 18px;
  }
  .pill.current {
    font-weight: 700;
    box-shadow: 0 0 8px color-mix(in srgb, var(--c) 55%, transparent);
  }
  .pill.stash {
    border-style: dashed;
  }
  svg {
    flex-shrink: 0;
    width: 11px;
    height: 11px;
    color: var(--c);
  }
  .label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .check {
    flex-shrink: 0;
    color: var(--c);
  }
  .more {
    flex-shrink: 0;
    padding: 0 6px;
    border-radius: 10px;
    background: var(--surface-3);
    color: var(--text-muted);
    font-size: 11px;
    line-height: 20px;
    cursor: default;
  }
</style>
