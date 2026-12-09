<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { i18n, t } from "$lib/i18n";
  import { theme } from "$lib/themes/theme.svelte";
  import { getDetail } from "$lib/stores/detail.svelte";
  import { ensureGraph, getGraph, loadGraphFor } from "$lib/stores/graph.svelte";
  import { getSearch } from "$lib/stores/search.svelte";
  import { getRepoCommit } from "$lib/stores/commit.svelte";
  import { ensureStatus, getRepoStatus } from "$lib/stores/status.svelte";
  import { ensureOps } from "$lib/stores/ops.svelte";
  import {
    clampWidth,
    loadWidths,
    saveWidths,
    type ColumnWidths,
    type ResizableColumn,
  } from "./columns";
  import { OVERSCAN, ROW_HEIGHT } from "./constants";
  import { drawGraph, graphWidth, readPalette, type Palette } from "./draw";
  import GraphRow from "./GraphRow.svelte";
  import WipRow from "./WipRow.svelte";
  import { displayTotal, navigate, toCommitIndex, toDisplayIndex } from "./wip";
  import SearchBar from "./SearchBar.svelte";

  let { path }: { path: string } = $props();

  const graph = $derived(getGraph(path));
  const total = $derived(graph.total);
  const search = $derived(getSearch(path));
  const detail = $derived(getDetail(path));
  const wipStatus = $derived(getRepoStatus(path));
  const hasWip = $derived(wipStatus.hasChanges);
  const draft = $derived(getRepoCommit(path));
  const rowsTotal = $derived(displayTotal(total, hasWip));
  const gWidth = $derived(graphWidth(graph.meta?.maxColumns ?? 1));

  let widths = $state<ColumnWidths>(loadWidths(globalThis.localStorage));
  const gridColumns = $derived(
    `${widths.ref}px ${gWidth}px minmax(160px, 1fr) ${widths.author}px ${widths.date}px ${widths.sha}px`,
  );

  let viewport = $state<HTMLDivElement>();
  let canvas = $state<HTMLCanvasElement>();
  let viewportHeight = $state(0);
  let rangeStart = $state(0);
  let rangeEnd = $state(0);
  let now = $state(Date.now());
  let palette: Palette | null = null;
  let frame = 0;
  let restored = false;

  const indices = $derived(
    Array.from({ length: Math.max(0, rangeEnd - rangeStart) }, (_, i) => rangeStart + i),
  );

  function updateRange(): void {
    if (!viewport) return;
    const top = viewport.scrollTop;
    const start = Math.max(0, Math.floor(top / ROW_HEIGHT) - OVERSCAN);
    const end = Math.min(
      rowsTotal,
      Math.ceil((top + viewport.clientHeight) / ROW_HEIGHT) + OVERSCAN,
    );
    if (start !== rangeStart) rangeStart = start;
    if (end !== rangeEnd) rangeEnd = end;
  }

  function onScroll(): void {
    if (!viewport) return;
    graph.scrollTop = viewport.scrollTop;
    updateRange();
    scheduleDraw();
  }

  function scheduleDraw(): void {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      draw();
    });
  }

  function draw(): void {
    if (!canvas || !viewport) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    palette ??= readPalette(viewport);
    const dpr = window.devicePixelRatio || 1;
    const w = gWidth;
    const h = viewport.clientHeight;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }
    drawGraph(ctx, {
      rowAt: (i) => graph.rowAt(i),
      total: graph.total,
      scrollTop: viewport.scrollTop,
      width: w,
      height: h,
      dpr,
      palette,
      selectedIndex: graph.selectedIndex,
      wip: hasWip ? { selected: graph.wipSelected, headIndex: graph.headIndex } : null,
    });
  }

  // Redraw on data, selection, size and theme changes.
  $effect(() => {
    void graph.version;
    void graph.selectedIndex;
    void graph.wipSelected;
    void graph.headIndex;
    void hasWip;
    void gWidth;
    void viewportHeight;
    void total;
    scheduleDraw();
  });

  $effect(() => {
    void theme.current;
    palette = null;
    scheduleDraw();
  });

  $effect(() => {
    void rowsTotal;
    void viewportHeight;
    updateRange();
  });

  $effect(() => {
    ensureGraph(path);
    ensureStatus(path);
    ensureOps(path);
  });

  // Anchor of the WIP node: the HEAD commit row.
  $effect(() => {
    void graph.meta;
    void graph.refreshHead();
  });

  // Drop the WIP selection when the working tree becomes clean.
  $effect(() => {
    if (graph.wipSelected && wipStatus.status && !hasWip) graph.wipSelected = false;
  });

  // Restore the scroll offset once the content has its height.
  $effect(() => {
    if (viewport && rowsTotal > 0 && !restored) {
      restored = true;
      viewport.scrollTop = graph.scrollTop;
    }
  });

  let handledReveal = untrack(() => graph.reveal?.nonce ?? 0);
  $effect(() => {
    const req = graph.reveal;
    if (!req || req.nonce === handledReveal || !viewport) return;
    handledReveal = req.nonce;
    const h = viewport.clientHeight;
    const top = toDisplayIndex(req.index, hasWip) * ROW_HEIGHT;
    if (req.center) {
      viewport.scrollTop = top - (h - ROW_HEIGHT) / 2;
    } else if (top < viewport.scrollTop) {
      viewport.scrollTop = top;
    } else if (top + ROW_HEIGHT > viewport.scrollTop + h) {
      viewport.scrollTop = top + ROW_HEIGHT - h;
    }
  });

  onMount(() => {
    const observer = new ResizeObserver(() => {
      if (viewport) viewportHeight = viewport.clientHeight;
    });
    if (viewport) observer.observe(viewport);
    const timer = setInterval(() => (now = Date.now()), 60_000);
    return () => {
      observer.disconnect();
      clearInterval(timer);
      if (frame) cancelAnimationFrame(frame);
    };
  });

  // Return keyboard focus to the list when the diff view closes.
  let diffWasOpen = false;
  $effect(() => {
    const open = detail.diffOpen;
    if (diffWasOpen && !open) viewport?.focus({ preventScroll: true });
    diffWasOpen = open;
  });

  function onWindowKeydown(event: KeyboardEvent): void {
    if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "f") {
      if (detail.diffOpen || wipStatus.diffOpen || total === 0) return;
      event.preventDefault();
      search.show();
    }
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape" && search.open) {
      search.close();
      return;
    }
    if (rowsTotal === 0) return;
    const page = Math.max(1, Math.floor((viewport?.clientHeight ?? 0) / ROW_HEIGHT) - 1);
    const current = graph.wipSelected
      ? 0
      : graph.selectedIndex === null
        ? -1
        : toDisplayIndex(graph.selectedIndex, hasWip);
    const next = navigate(event.key, current, rowsTotal, page);
    if (next === null) return;
    event.preventDefault();
    selectDisplay(Math.min(Math.max(0, next), rowsTotal - 1), "nearest");
  }

  /** Selects the row at a display index (the WIP row or a commit). */
  function selectDisplay(display: number, reveal: "none" | "nearest" = "none"): void {
    const commitIndex = toCommitIndex(display, hasWip);
    if (commitIndex === null) graph.selectWip(reveal !== "none");
    else void graph.selectIndex(commitIndex, reveal);
  }

  function select(display: number): void {
    selectDisplay(display);
    viewport?.focus({ preventScroll: true });
  }

  function resizeStart(event: PointerEvent, column: ResizableColumn, dir: 1 | -1): void {
    const target = event.currentTarget as HTMLElement;
    target.setPointerCapture(event.pointerId);
    const startX = event.clientX;
    const startWidth = widths[column];
    const move = (e: PointerEvent) => {
      widths[column] = clampWidth(column, startWidth + dir * (e.clientX - startX));
    };
    const up = () => {
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
      target.removeEventListener("pointercancel", up);
      saveWidths(globalThis.localStorage, widths);
    };
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
    target.addEventListener("pointercancel", up);
  }

  const count = $derived(new Intl.NumberFormat(i18n.locale).format(total));
</script>

<svelte:window onkeydown={onWindowKeydown} />

<section class="graph" style:--grid-columns={gridColumns}>
  <div class="bar">
    <button
      class="refresh"
      class:spin={graph.loading}
      title={t("graph.refresh")}
      aria-label={t("graph.refresh")}
      disabled={graph.loading}
      onclick={() => void loadGraphFor(path)}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path
          d="M13 8a5 5 0 1 1-1.6-3.7M13 2.5V5h-2.5"
          fill="none"
          stroke="currentColor"
          stroke-width="1.6"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      </svg>
    </button>
    {#if graph.meta}
      <span class="count">{t("graph.commits", { count })}</span>
    {/if}
    <span class="grow"></span>
    <button
      class="refresh"
      class:active={search.open}
      title={t("graph.search")}
      aria-label={t("graph.search")}
      disabled={total === 0}
      onclick={() => (search.open ? search.close() : search.show())}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" stroke-width="1.6" />
        <path
          d="M10.5 10.5L14 14"
          stroke="currentColor"
          stroke-width="1.6"
          stroke-linecap="round"
        />
      </svg>
    </button>
  </div>

  <div class="header">
    <div class="h">
      {t("graph.col.refs")}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="grip right" onpointerdown={(e) => resizeStart(e, "ref", 1)}></div>
    </div>
    <div class="h">{t("graph.col.graph")}</div>
    <div class="h">{t("graph.col.message")}</div>
    <div class="h">
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="grip left" onpointerdown={(e) => resizeStart(e, "author", -1)}></div>
      {t("graph.col.author")}
    </div>
    <div class="h">
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="grip left" onpointerdown={(e) => resizeStart(e, "date", -1)}></div>
      {t("graph.col.date")}
    </div>
    <div class="h">
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="grip left" onpointerdown={(e) => resizeStart(e, "sha", -1)}></div>
      {t("graph.col.sha")}
    </div>
  </div>

  {#if graph.error && !graph.meta}
    <div class="state error">
      <p>{t("graph.error", { message: graph.error })}</p>
      <button class="retry" onclick={() => void loadGraphFor(path)}>{t("graph.retry")}</button>
    </div>
  {:else if !graph.meta}
    <div class="skeleton" aria-busy="true" aria-label={t("status.loading")}>
      {#each Array.from({ length: 24 }, (_, i) => i) as i (i)}
        <div class="sk-row" style:opacity={1 - i / 28}>
          <span class="sk-dot"></span>
          <span class="sk-line" style:width="{35 + ((i * 37) % 45)}%"></span>
        </div>
      {/each}
    </div>
  {:else if total === 0 && !hasWip}
    <div class="state"><p>{t("graph.empty")}</p></div>
  {/if}

  <div
    class="viewport"
    class:hidden={!graph.meta || rowsTotal === 0}
    bind:this={viewport}
    tabindex="0"
    role="listbox"
    aria-label={t("graph.title")}
    onscroll={onScroll}
    onkeydown={onKeydown}
  >
    <div class="content" style:height="{rowsTotal * ROW_HEIGHT}px">
      <div class="sticky">
        <canvas
          bind:this={canvas}
          style:left="{widths.ref}px"
          style:width="{gWidth}px"
          style:height="{viewportHeight}px"
        ></canvas>
      </div>
      {#each indices as i (i)}
        {@const c = toCommitIndex(i, hasWip)}
        {#if c === null}
          <WipRow
            selected={graph.wipSelected}
            count={wipStatus.count}
            draft={draft.summary}
            onselect={() => select(i)}
          />
        {:else}
          <GraphRow
            {path}
            row={graph.rowAt(c)}
            index={i}
            selected={!graph.wipSelected && graph.selectedIndex === c}
            match={search.matches.has(c)}
            refWidth={widths.ref}
            {now}
            onselect={select}
          />
        {/if}
      {/each}
    </div>
  </div>

  {#if search.open}
    <SearchBar {path} />
  {/if}
</section>

<style>
  .graph {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg);
  }
  .bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 34px;
    padding: 0 10px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
  }
  .refresh {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .refresh:hover:not(:disabled) {
    background: var(--hover);
    color: var(--accent);
  }
  .refresh svg {
    width: 15px;
    height: 15px;
  }
  .refresh.spin svg {
    animation: spin 0.9s linear infinite;
  }
  .grow {
    flex: 1;
  }
  .refresh.active {
    background: var(--surface-3);
    color: var(--accent);
  }
  .count {
    font-size: 12px;
    color: var(--text-muted);
  }
  .header {
    flex-shrink: 0;
    display: grid;
    grid-template-columns: var(--grid-columns);
    height: 26px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .h {
    position: relative;
    display: flex;
    align-items: center;
    padding: 0 8px;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
  }
  .grip {
    position: absolute;
    top: 4px;
    bottom: 4px;
    width: 9px;
    cursor: col-resize;
    touch-action: none;
  }
  .grip.right {
    right: 0;
  }
  .grip.left {
    left: 0;
  }
  .grip::after {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    left: 4px;
    width: 1px;
    background: var(--border-strong);
  }
  .grip:hover::after {
    background: var(--accent);
  }
  .viewport {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-x: hidden;
    overflow-y: auto;
    outline: none;
  }
  .viewport.hidden {
    display: none;
  }
  .content {
    position: relative;
    overflow: hidden;
  }
  .sticky {
    position: sticky;
    top: 0;
    height: 0;
    z-index: 2;
    pointer-events: none;
  }
  canvas {
    position: absolute;
    top: 0;
  }
  .state {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    color: var(--text-muted);
    font-size: 14px;
  }
  .state p {
    margin: 0;
  }
  .retry {
    padding: 6px 14px;
    border: 1px solid var(--accent);
    border-radius: 6px;
    background: transparent;
    color: var(--accent);
    font: inherit;
    cursor: pointer;
  }
  .retry:hover {
    background: var(--hover);
  }
  .skeleton {
    flex: 1;
    overflow: hidden;
  }
  .sk-row {
    display: flex;
    align-items: center;
    gap: 14px;
    height: 28px;
    padding: 0 14px 0 224px;
  }
  .sk-dot,
  .sk-line {
    background: linear-gradient(
      90deg,
      var(--surface-2) 25%,
      var(--surface-3) 50%,
      var(--surface-2) 75%
    );
    background-size: 200% 100%;
    animation: shimmer 1.4s linear infinite;
  }
  .sk-dot {
    width: 20px;
    height: 20px;
    border-radius: 50%;
  }
  .sk-line {
    height: 10px;
    border-radius: 5px;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes shimmer {
    to {
      background-position: -200% 0;
    }
  }
</style>
