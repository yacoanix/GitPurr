<script lang="ts">
  import { tick } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import { getGraph } from "#lib/stores/graph.svelte.ts";
  import { getSearch } from "#lib/stores/search.svelte.ts";

  let { path }: { path: string } = $props();

  const search = $derived(getSearch(path));
  const graph = $derived(getGraph(path));
  let input = $state<HTMLInputElement>();

  const hasQuery = $derived(search.query.trim() !== "");
  const label = $derived(
    search.results.length === 0
      ? t("search.none")
      : t("search.count", {
          current: search.current + 1,
          total: search.capped ? `${search.results.length}+` : search.results.length,
        }),
  );

  // Focus when opened (also when Ctrl+F is pressed while already open).
  $effect(() => {
    if (search.open) void tick().then(() => input?.select());
  });

  // Results refer to row indices: recompute them when the graph is reloaded.
  let lastMeta: unknown;
  $effect(() => {
    const meta = graph.meta;
    if (lastMeta !== undefined && meta !== lastMeta && search.open) search.refresh();
    lastMeta = meta;
  });

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      search.close();
    } else if (event.key === "Enter") {
      event.preventDefault();
      void search.step(event.shiftKey ? -1 : 1);
    }
  }
</script>

<div class="search" role="search">
  <input
    bind:this={input}
    type="text"
    placeholder={t("search.placeholder")}
    aria-label={t("search.placeholder")}
    value={search.query}
    oninput={(e) => search.setQuery(e.currentTarget.value)}
    onkeydown={onKeydown}
    spellcheck="false"
  />
  <span class="count" class:none={hasQuery && search.results.length === 0}>
    {#if search.error}
      {t("search.error", { message: search.error })}
    {:else if hasQuery}
      {label}
    {/if}
  </span>
  <button
    title={t("search.prev")}
    aria-label={t("search.prev")}
    disabled={search.results.length === 0}
    onclick={() => void search.step(-1)}
  >
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M4 10l4-4 4 4"
        stroke="currentColor"
        stroke-width="1.7"
        fill="none"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
  </button>
  <button
    title={t("search.next")}
    aria-label={t("search.next")}
    disabled={search.results.length === 0}
    onclick={() => void search.step(1)}
  >
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M4 6l4 4 4-4"
        stroke="currentColor"
        stroke-width="1.7"
        fill="none"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
  </button>
  <button title={t("search.close")} aria-label={t("search.close")} onclick={() => search.close()}>
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M4 4l8 8M12 4l-8 8"
        stroke="currentColor"
        stroke-width="1.7"
        fill="none"
        stroke-linecap="round"
      />
    </svg>
  </button>
</div>

<style>
  .search {
    position: absolute;
    top: 38px;
    right: 18px;
    z-index: 6;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 5px 6px 5px 8px;
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
  }
  input {
    width: 220px;
    padding: 4px 6px;
    border: 1px solid var(--border);
    border-radius: 5px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    outline: none;
  }
  input:focus {
    border-color: var(--accent);
  }
  .count {
    min-width: 60px;
    padding: 0 4px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
    text-align: center;
    white-space: nowrap;
  }
  .count.none {
    color: var(--diff-del-fg);
  }
  button {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: none;
    border-radius: 5px;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    background: var(--hover);
    color: var(--accent);
  }
  button:disabled {
    opacity: 0.35;
    cursor: default;
  }
  button svg {
    width: 14px;
    height: 14px;
  }
</style>
