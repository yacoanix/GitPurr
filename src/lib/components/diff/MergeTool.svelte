<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import ConfirmDialog from "#lib/components/common/ConfirmDialog.svelte";
  import { getRepoOps } from "#lib/stores/ops.svelte.ts";
  import { tick, untrack } from "svelte";
  import { highlightLine } from "./highlight";
  import {
    buildOutput,
    countConflicts,
    paneBlocks,
    parseConflicts,
    sideState,
    takeAll,
    toFileText,
    toggleSide,
    togglePick,
    type ConflictRegion,
    type MergeSide,
    type ParsedMerge,
    type Pick,
    type Resolution,
  } from "./merge";

  interface Props {
    path: string;
    file: string;
    /** Working file including the conflict markers. */
    merged: string;
    language: string | null;
    /** The output differs from what was last saved or loaded. */
    dirty?: boolean;
  }

  let { path, file, merged, language, dirty = $bindable(false) }: Props = $props();

  const ops = $derived(getRepoOps(path));

  let parsed = $state.raw<ParsedMerge>(parseConflicts(untrack(() => merged)));
  let resolutions = $state.raw<Resolution[]>([]);
  let output = $state("");
  /** Output text as last loaded or saved. */
  let cleanOutput = $state("");
  /** File text this view loaded or wrote last; reloads of the same text are ignored. */
  let knownText = "";
  let current = $state(0);

  let pendingApply = $state.raw<Resolution[] | null>(null);
  let pendingSave = $state(false);

  let sides = $state<HTMLDivElement>();
  let editor = $state<HTMLTextAreaElement>();
  let gutter = $state<HTMLPreElement>();

  const blocks = $derived(paneBlocks(parsed));
  const total = $derived(parsed.conflicts.length);
  const generated = $derived(buildOutput(parsed, resolutions, "\n"));
  const edited = $derived(output !== generated);
  const unresolved = $derived(countConflicts(output));
  const resolvedCount = $derived(resolutions.filter((r) => r !== null).length);
  const lineCount = $derived(output === "" ? 1 : output.split("\n").length);
  const numbers = $derived(Array.from({ length: lineCount }, (_, i) => i + 1).join("\n"));

  function load(text: string): void {
    parsed = parseConflicts(text);
    resolutions = parsed.conflicts.map(() => null);
    output = buildOutput(parsed, resolutions, "\n");
    cleanOutput = output;
    knownText = text;
    current = 0;
    pendingApply = null;
  }

  load(untrack(() => merged));

  // A changed file on disk replaces the view, unless it is what we wrote or we hold edits.
  $effect(() => {
    const text = merged;
    untrack(() => {
      if (text === knownText || dirty) return;
      load(text);
    });
  });

  $effect(() => {
    dirty = output !== cleanOutput;
  });

  function apply(next: Resolution[]): void {
    if (edited) {
      pendingApply = next;
      return;
    }
    resolutions = next;
    output = buildOutput(parsed, next, "\n");
  }

  function confirmApply(): void {
    const next = pendingApply;
    pendingApply = null;
    if (!next) return;
    resolutions = next;
    output = buildOutput(parsed, next, "\n");
  }

  function setResolution(index: number, value: Resolution): void {
    const next = resolutions.slice();
    next[index] = value;
    apply(next);
  }

  function pickLine(region: ConflictRegion, side: MergeSide, index: number): void {
    setResolution(region.index, togglePick(resolutions[region.index] ?? null, { side, index }));
  }

  function pickSide(region: ConflictRegion, side: MergeSide): void {
    setResolution(region.index, toggleSide(region, resolutions[region.index] ?? null, side));
  }

  function takeEverything(side: MergeSide): void {
    apply(takeAll(parsed, side));
  }

  /** Position (from 1) of a line in the output order of its conflict, 0 when not taken. */
  function order(region: ConflictRegion, side: MergeSide, index: number): number {
    const picks: Pick[] = resolutions[region.index] ?? [];
    return picks.findIndex((p) => p.side === side && p.index === index) + 1;
  }

  async function go(index: number): Promise<void> {
    if (total === 0) return;
    current = Math.min(total - 1, Math.max(0, index));
    await tick();
    sides
      ?.querySelector(`[data-conflict="${current}"]`)
      ?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }

  function syncGutter(): void {
    if (gutter && editor) gutter.scrollTop = editor.scrollTop;
  }

  async function save(markResolved: boolean): Promise<void> {
    const outcome = await ops.saveConflict(file, toFileText(output, parsed.eol), !markResolved);
    if (!outcome.ok) return;
    cleanOutput = output;
    knownText = toFileText(output, parsed.eol);
    if (markResolved) await ops.markResolved([file]);
  }

  function saveAndResolve(): void {
    if (unresolved > 0) pendingSave = true;
    else void save(true);
  }

  function confirmSave(): void {
    pendingSave = false;
    void save(true);
  }

  const html = (text: string): string => highlightLine(text, language);
  const label = (marker: string): string => marker.replace(/^[<>|=]{7}\s*/, "");
</script>

<!-- highlight.js escapes the text it returns, so the HTML is safe. -->
<!-- eslint-disable svelte/no-at-html-tags -->
{#snippet side(region: ConflictRegion, which: MergeSide)}
  {@const lines = which === "ours" ? region.ours : region.theirs}
  {@const state = sideState(region, resolutions[region.index] ?? null, which)}
  <div class="col {which}">
    <label class="chead">
      <input
        type="checkbox"
        checked={state === "all"}
        indeterminate={state === "some"}
        onchange={() => pickSide(region, which)}
      />
      <span class="who">
        {which === "ours" ? t("conflict.ours.short") : t("conflict.theirs.short")}
      </span>
      <span class="ref">{label(which === "ours" ? region.startMarker : region.endMarker)}</span>
    </label>
    {#each lines as line, i (i)}
      {@const n = order(region, which, i)}
      <label class="cline" class:taken={n > 0}>
        <input type="checkbox" checked={n > 0} onchange={() => pickLine(region, which, i)} />
        <span class="ord">{n > 0 ? n : ""}</span>
        <span class="txt">{@html html(line)}</span>
      </label>
    {:else}
      <div class="cline none">{t("conflict.emptySide")}</div>
    {/each}
  </div>
{/snippet}
<!-- eslint-enable svelte/no-at-html-tags -->

<div class="tool">
  <div class="bar">
    <button
      class="icon"
      title={t("conflict.prev")}
      aria-label={t("conflict.prev")}
      disabled={total === 0 || current <= 0}
      onclick={() => void go(current - 1)}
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
      class="icon"
      title={t("conflict.next")}
      aria-label={t("conflict.next")}
      disabled={total === 0 || current >= total - 1}
      onclick={() => void go(current + 1)}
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
    <span class="counter">{t("conflict.counter", { current: current + 1, total })}</span>
    <span class="muted">{t("conflict.resolvedCount", { count: resolvedCount })}</span>
    <button class="btn" onclick={() => takeEverything("ours")}>{t("conflict.takeAllOurs")}</button>
    <button class="btn" onclick={() => takeEverything("theirs")}>
      {t("conflict.takeAllTheirs")}
    </button>
    <span class="spacer"></span>
    {#if dirty}<span class="muted">{t("conflict.unsaved")}</span>{/if}
    <button class="btn" disabled={ops.busy || !dirty} onclick={() => void save(false)}>
      {t("conflict.save")}
    </button>
    <button class="btn primary" disabled={ops.busy} onclick={saveAndResolve}>
      {t("conflict.saveResolve")}
    </button>
  </div>

  <div class="sides" bind:this={sides}>
    <div class="titles">
      <div>{t("conflict.ours")}</div>
      <div>{t("conflict.theirs")}</div>
    </div>
    {#each blocks as block, b (b)}
      {#if block.kind === "context"}
        <div class="blk">
          {#each [0, 1] as col (col)}
            <div class="col ctx">
              {#each block.lines as line, i (i)}
                <!-- eslint-disable-next-line svelte/no-at-html-tags -->
                <div class="cline plain"><span class="txt">{@html html(line)}</span></div>
              {/each}
            </div>
          {/each}
        </div>
      {:else if block.kind === "gap"}
        <div class="gap">{t("conflict.unchanged", { count: block.hidden })}</div>
      {:else}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div
          class="blk conflict"
          class:active={block.region.index === current}
          data-conflict={block.region.index}
          onclick={() => (current = block.region.index)}
        >
          {@render side(block.region, "ours")}
          {@render side(block.region, "theirs")}
        </div>
      {/if}
    {/each}
  </div>

  <div class="out">
    <div class="otitle">
      <span>{t("conflict.output")}</span>
      {#if edited}<span class="muted">{t("conflict.edited")}</span>{/if}
      {#if unresolved > 0}<span class="warn">
          {t("conflict.markersLeft", { count: unresolved })}
        </span>{/if}
    </div>
    <div class="editor">
      <pre class="gutter" bind:this={gutter} aria-hidden="true">{numbers}</pre>
      <textarea
        bind:this={editor}
        bind:value={output}
        onscroll={syncGutter}
        wrap="off"
        spellcheck="false"
        autocomplete="off"
        aria-label={t("conflict.output")}></textarea>
    </div>
  </div>
</div>

<ConfirmDialog
  open={pendingApply !== null}
  title={t("conflict.rebuild.title")}
  message={t("conflict.rebuild.message")}
  confirmLabel={t("conflict.rebuild.confirm")}
  danger
  onconfirm={confirmApply}
  oncancel={() => (pendingApply = null)}
/>

<ConfirmDialog
  open={pendingSave}
  title={t("conflict.unresolved.title")}
  message={t("conflict.unresolved.message", { count: unresolved })}
  confirmLabel={t("conflict.unresolved.confirm")}
  danger
  onconfirm={confirmSave}
  oncancel={() => (pendingSave = false)}
/>

<style>
  .tool {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-rows: auto minmax(0, 1.1fr) minmax(0, 1fr);
    font-family: var(--mono);
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
    font-family: inherit;
    font-size: calc(12.5px * var(--ui-scale, 1));
  }
  .spacer {
    flex: 1;
  }
  .counter {
    font-weight: 600;
  }
  .muted {
    color: var(--text-faint);
  }
  .warn {
    color: var(--status-deleted);
  }
  .icon {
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
  .icon:hover:not(:disabled) {
    background: var(--hover);
    color: var(--accent);
  }
  .icon:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .icon svg {
    width: 15px;
    height: 15px;
  }
  .btn {
    padding: 3px 12px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(12.5px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .btn:hover:not(:disabled) {
    background: var(--hover);
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .btn.primary {
    border-color: var(--accent);
    color: var(--accent);
  }
  .sides {
    min-height: 0;
    overflow: auto;
    font-size: calc(12px * var(--ui-scale, 1));
    border-bottom: 1px solid var(--border);
  }
  .titles {
    position: sticky;
    top: 0;
    z-index: 1;
    display: grid;
    grid-template-columns: 1fr 1fr;
    background: var(--surface-2);
    border-bottom: 1px solid var(--border);
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .titles div {
    padding: 5px 12px;
  }
  .titles div:first-child {
    border-right: 1px solid var(--border);
  }
  .blk {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  }
  .blk.conflict {
    border-top: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
    cursor: default;
  }
  .blk.conflict.active {
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .col {
    min-width: 0;
  }
  .col:first-child {
    border-right: 1px solid var(--border);
  }
  .chead {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 2px 8px;
    background: var(--surface-2);
    color: var(--text-muted);
    cursor: pointer;
  }
  .who {
    font-weight: 700;
    color: var(--text);
  }
  .ref {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cline {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 20px;
    line-height: 20px;
    padding: 0 8px;
    white-space: pre;
    cursor: pointer;
  }
  .cline.plain {
    cursor: default;
    padding-left: 30px;
  }
  .cline.none {
    cursor: default;
    color: var(--text-faint);
    font-style: italic;
  }
  .col.ours .cline:not(.plain):not(.none) {
    background: var(--diff-add-bg);
  }
  .col.theirs .cline:not(.plain):not(.none) {
    background: var(--diff-del-bg);
  }
  .cline.taken {
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .cline input,
  .chead input {
    margin: 0;
    accent-color: var(--accent);
  }
  .ord {
    flex-shrink: 0;
    width: 14px;
    text-align: center;
    font-size: calc(10px * var(--ui-scale, 1));
    color: var(--accent);
  }
  .txt {
    min-width: 0;
    overflow: hidden;
  }
  .gap {
    padding: 2px 12px;
    background: var(--surface-1);
    color: var(--text-faint);
    font-style: italic;
  }
  .out {
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .otitle {
    flex-shrink: 0;
    display: flex;
    gap: 12px;
    padding: 5px 12px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-2);
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .editor {
    flex: 1;
    min-height: 0;
    display: flex;
    font-size: calc(12px * var(--ui-scale, 1));
    line-height: 20px;
  }
  .gutter {
    flex-shrink: 0;
    margin: 0;
    padding: 4px 8px 4px 12px;
    min-width: 44px;
    overflow: hidden;
    text-align: right;
    color: var(--text-faint);
    background: var(--surface-1);
    font: inherit;
    user-select: none;
  }
  textarea {
    flex: 1;
    min-width: 0;
    margin: 0;
    padding: 4px 8px;
    border: none;
    outline: none;
    resize: none;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    line-height: 20px;
    white-space: pre;
    tab-size: 4;
  }
  .sides :global(.hljs-keyword),
  .sides :global(.hljs-selector-tag),
  .sides :global(.hljs-tag),
  .sides :global(.hljs-name),
  .sides :global(.hljs-section) {
    color: var(--syntax-keyword);
  }
  .sides :global(.hljs-string),
  .sides :global(.hljs-regexp),
  .sides :global(.hljs-symbol),
  .sides :global(.hljs-addition) {
    color: var(--syntax-string);
  }
  .sides :global(.hljs-number),
  .sides :global(.hljs-literal) {
    color: var(--syntax-number);
  }
  .sides :global(.hljs-comment),
  .sides :global(.hljs-quote),
  .sides :global(.hljs-meta) {
    color: var(--syntax-comment);
    font-style: italic;
  }
  .sides :global(.hljs-title),
  .sides :global(.hljs-function) {
    color: var(--syntax-function);
  }
  .sides :global(.hljs-type),
  .sides :global(.hljs-built_in),
  .sides :global(.hljs-class) {
    color: var(--syntax-type);
  }
  .sides :global(.hljs-variable),
  .sides :global(.hljs-attr),
  .sides :global(.hljs-attribute),
  .sides :global(.hljs-property),
  .sides :global(.hljs-params) {
    color: var(--syntax-variable);
  }
</style>
