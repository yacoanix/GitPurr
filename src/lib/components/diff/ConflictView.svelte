<script lang="ts">
  import Loading from "#lib/components/common/Loading.svelte";
  import { t } from "#lib/i18n/index.ts";
  import { getRepoOps } from "#lib/stores/ops.svelte.ts";
  import ConfirmDialog from "#lib/components/common/ConfirmDialog.svelte";
  import { conflictLines, type ConflictLine } from "./conflict";
  import MergeTool from "./MergeTool.svelte";
  import { countConflicts } from "./merge";
  import { languageFor } from "./highlight";
  import { splitPath } from "./tree";

  let { path }: { path: string } = $props();

  const ops = $derived(getRepoOps(path));
  const file = $derived(ops.conflictFile ?? "");
  const versions = $derived(ops.conflict);
  const language = $derived(languageFor(file));
  const parts = $derived(splitPath(file));

  interface Pane {
    key: "ours" | "theirs" | "merged";
    title: string;
    text: string | null;
  }

  const panes = $derived<Pane[]>([
    { key: "ours", title: t("conflict.ours"), text: versions?.ours ?? null },
    { key: "theirs", title: t("conflict.theirs"), text: versions?.theirs ?? null },
    { key: "merged", title: t("conflict.result"), text: versions?.merged ?? "" },
  ]);

  function render(text: string | null): { lines: ConflictLine[]; hidden: number } {
    return conflictLines(text ?? "", language);
  }

  async function resolveWith(side: "ours" | "theirs"): Promise<void> {
    await ops.resolveWith(file, side);
  }

  async function markResolved(): Promise<void> {
    await ops.markResolved([file]);
  }

  let dirty = $state(false);
  let confirmClose = $state(false);
  /** The merge tool stays once shown, even after saving removed the last marker. */
  let toolFile = $state<string | null>(null);
  const hasMarkers = $derived(
    !!versions && !versions.isBinary && countConflicts(versions.merged) > 0,
  );
  $effect(() => {
    if (hasMarkers) toolFile = file;
  });
  const showTool = $derived(!!versions && !versions.isBinary && (hasMarkers || toolFile === file));

  function requestClose(): void {
    if (showTool && dirty) confirmClose = true;
    else ops.closeConflict();
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.defaultPrevented || confirmClose) return;
    if (event.target instanceof HTMLTextAreaElement || event.target instanceof HTMLInputElement) {
      return;
    }
    if (event.key === "Escape") requestClose();
  }
</script>

<svelte:window onkeydown={onKeydown} />

<section class="conflict" aria-label={t("conflict.title")}>
  <header>
    <button
      class="icon"
      title={t("diff.close")}
      aria-label={t("diff.close")}
      onclick={requestClose}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path
          d="M10 3L5 8l5 5"
          stroke="currentColor"
          stroke-width="1.7"
          fill="none"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      </svg>
    </button>
    <span class="badge">!</span>
    <span class="file" title={file}>
      <span class="dir">{parts.dir}</span><span class="name">{parts.name}</span>
    </span>
    <span class="spacer"></span>
    {#if !showTool}
      <button class="btn" disabled={ops.busy} onclick={() => void resolveWith("ours")}>
        {t("conflict.useOurs")}
      </button>
      <button class="btn" disabled={ops.busy} onclick={() => void resolveWith("theirs")}>
        {t("conflict.useTheirs")}
      </button>
      <button class="btn primary" disabled={ops.busy} onclick={() => void markResolved()}>
        {t("conflict.markResolved")}
      </button>
    {/if}
  </header>

  {#if ops.conflictLoading && !versions}
    <p class="state"><Loading text={t("status.loading")} /></p>
  {:else if ops.conflictError}
    <p class="state error">{ops.conflictError}</p>
  {:else if versions?.isBinary}
    <p class="state">{t("conflict.binary")}</p>
  {:else if versions && showTool}
    <MergeTool {path} {file} merged={versions.merged} {language} bind:dirty />
  {:else if versions}
    <div class="panes">
      {#each panes as pane (pane.key)}
        {@const view = render(pane.text)}
        <div class="pane">
          <div class="ptitle">{pane.title}</div>
          <div class="body">
            {#if pane.text === null}
              <p class="missing">{t("conflict.missing")}</p>
            {:else}
              {#each view.lines as line (line.no)}
                <div class="line" class:marker={line.marker !== null} data-marker={line.marker}>
                  <span class="no">{line.no}</span>
                  <!-- highlight.js output is escaped -->
                  <!-- eslint-disable-next-line svelte/no-at-html-tags -->
                  <span class="text">{@html line.html}</span>
                </div>
              {/each}
              {#if view.hidden > 0}
                <p class="missing">{t("conflict.truncated", { count: view.hidden })}</p>
              {/if}
            {/if}
          </div>
        </div>
      {/each}
    </div>
  {/if}
</section>

<ConfirmDialog
  open={confirmClose}
  title={t("conflict.close.title")}
  message={t("conflict.close.message")}
  confirmLabel={t("conflict.close.confirm")}
  danger
  onconfirm={() => {
    confirmClose = false;
    ops.closeConflict();
  }}
  oncancel={() => (confirmClose = false)}
/>

<style>
  .conflict {
    position: absolute;
    inset: 0;
    z-index: 5;
    display: flex;
    flex-direction: column;
    min-width: 0;
    background: var(--bg);
    --mono: var(--diff-font, "JetBrains Mono", "Cascadia Code", Consolas, "Ubuntu Mono", monospace);
  }
  header {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 38px;
    padding: 0 10px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .icon {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: none;
    border-radius: 5px;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .icon:hover {
    background: var(--hover);
    color: var(--text);
  }
  .icon svg {
    width: 15px;
    height: 15px;
  }
  .badge {
    display: inline-grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border-radius: 4px;
    background: var(--status-deleted);
    color: var(--bg);
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 700;
  }
  .file {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dir {
    color: var(--text-muted);
  }
  .name {
    font-weight: 600;
  }
  .spacer {
    flex: 1;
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
  .state {
    margin: 24px;
    color: var(--text-muted);
  }
  .state.error {
    color: var(--status-deleted);
  }
  .panes {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
  .pane {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--border);
  }
  .pane:last-child {
    border-right: none;
  }
  .ptitle {
    flex-shrink: 0;
    padding: 6px 12px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-2);
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    font-family: var(--mono);
    font-size: calc(12px * var(--ui-scale, 1));
    user-select: text;
  }
  .line {
    display: flex;
    min-height: 20px;
    line-height: 20px;
    white-space: pre;
  }
  .no {
    flex-shrink: 0;
    width: 44px;
    padding-right: 8px;
    text-align: right;
    color: var(--text-faint);
    user-select: none;
  }
  .text {
    padding-right: 12px;
  }
  .line.marker {
    font-weight: 700;
  }
  .line[data-marker="ours"] {
    background: var(--diff-add-bg);
    color: var(--diff-add-fg);
  }
  .line[data-marker="theirs"] {
    background: var(--diff-del-bg);
    color: var(--diff-del-fg);
  }
  .line[data-marker="separator"],
  .line[data-marker="base"] {
    background: var(--surface-3);
    color: var(--text-muted);
  }
  .missing {
    margin: 12px;
    font-family: inherit;
    color: var(--text-faint);
    font-style: italic;
  }
  .body :global(.hljs-keyword),
  .body :global(.hljs-selector-tag),
  .body :global(.hljs-tag),
  .body :global(.hljs-name),
  .body :global(.hljs-section) {
    color: var(--syntax-keyword);
  }
  .body :global(.hljs-string),
  .body :global(.hljs-regexp),
  .body :global(.hljs-symbol),
  .body :global(.hljs-addition) {
    color: var(--syntax-string);
  }
  .body :global(.hljs-number),
  .body :global(.hljs-literal) {
    color: var(--syntax-number);
  }
  .body :global(.hljs-comment),
  .body :global(.hljs-quote),
  .body :global(.hljs-meta) {
    color: var(--syntax-comment);
    font-style: italic;
  }
  .body :global(.hljs-title),
  .body :global(.hljs-function) {
    color: var(--syntax-function);
  }
  .body :global(.hljs-type),
  .body :global(.hljs-built_in),
  .body :global(.hljs-class) {
    color: var(--syntax-type);
  }
  .body :global(.hljs-variable),
  .body :global(.hljs-attr),
  .body :global(.hljs-attribute),
  .body :global(.hljs-property),
  .body :global(.hljs-params) {
    color: var(--syntax-variable);
  }
</style>
