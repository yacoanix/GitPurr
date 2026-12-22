<script lang="ts">
  import { tick } from "svelte";
  import type { TodoAction } from "#lib/api/ops.ts";
  import { t, type MessageKey } from "#lib/i18n/index.ts";
  import {
    REBASE_ACTIONS,
    closeRebaseEditor,
    type RebaseEditor,
  } from "#lib/stores/rebase.svelte.ts";
  import { getRepoOps } from "#lib/stores/ops.svelte.ts";
  import { startRebase } from "#lib/stores/rewrite.ts";

  interface Props {
    path: string;
    editor: RebaseEditor;
  }

  let { path, editor }: Props = $props();

  const ops = $derived(getRepoOps(path));
  const busy = $derived(ops.busy);
  let rowElements = $state<HTMLElement[]>([]);
  /** Index of the row being dragged, `null` when idle. */
  let dragging = $state<number | null>(null);

  const baseLabel = $derived(editor.plan.base ? editor.plan.base.slice(0, 7) : t("rebase.root"));
  const needsStash = $derived(editor.plan.dirty && !editor.autostash);
  const canStart = $derived(editor.valid && !needsStash && !busy);
  const problem = $derived(editor.problem);

  function commitsLabel(n: number): string {
    return t(n === 1 ? "rebase.commits.one" : "rebase.commits", { n });
  }

  function actionLabel(action: TodoAction): string {
    return t(`rebase.action.${action}` as MessageKey);
  }

  function actionHint(action: TodoAction): string {
    return t(`rebase.action.${action}.hint` as MessageKey);
  }

  async function focusRow(index: number): Promise<void> {
    await tick();
    rowElements[index]?.focus();
  }

  function isTextField(target: EventTarget | null): boolean {
    const tag = (target as HTMLElement | null)?.tagName;
    return tag === "TEXTAREA" || tag === "INPUT";
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      if (dragging === null) closeRebaseEditor();
      return;
    }
    if (isTextField(event.target) || event.ctrlKey || event.metaKey) return;
    if (event.altKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
      event.preventDefault();
      if (event.key === "ArrowUp") editor.moveSelectedUp();
      else editor.moveSelectedDown();
      void focusRow(editor.selected);
      return;
    }
    if (event.altKey) return;
    if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      event.preventDefault();
      editor.select(editor.selected + (event.key === "ArrowUp" ? -1 : 1));
      void focusRow(editor.selected);
      return;
    }
    if (editor.handleActionKey(event.key)) event.preventDefault();
  }

  function onSelectChange(index: number, event: Event): void {
    editor.setAction(index, (event.target as HTMLSelectElement).value as TodoAction);
  }

  /** Pointer-based drag & drop (HTML5 DnD is unreliable in the webviews). */
  function beginDrag(event: PointerEvent, index: number): void {
    if (event.button !== 0 || busy) return;
    event.preventDefault();
    editor.select(index);
    dragging = index;
    document.body.classList.add("dragging-rebase");

    const move = (e: PointerEvent): void => {
      if (dragging === null) return;
      const row = document.elementFromPoint(e.clientX, e.clientY)?.closest("[data-row]");
      const over = row ? Number((row as HTMLElement).dataset.row) : NaN;
      if (Number.isInteger(over) && over !== dragging) {
        editor.move(dragging, over);
        dragging = over;
      }
    };
    const end = (): void => {
      window.removeEventListener("pointermove", move, true);
      window.removeEventListener("pointerup", end, true);
      window.removeEventListener("pointercancel", end, true);
      document.body.classList.remove("dragging-rebase");
      const finished = dragging;
      dragging = null;
      if (finished !== null) void focusRow(finished);
    };
    window.addEventListener("pointermove", move, true);
    window.addEventListener("pointerup", end, true);
    window.addEventListener("pointercancel", end, true);
  }

  function problemText(): string {
    switch (problem) {
      case "firstSquash":
        return t("rebase.problem.firstSquash");
      case "emptyMessage":
        return t("rebase.problem.emptyMessage");
      case "nothing":
        return t("rebase.problem.nothing");
      default:
        return "";
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={() => !busy && closeRebaseEditor()}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="rebase-title"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <header>
      <h3 id="rebase-title">{t("rebase.title", { branch: editor.plan.branch })}</h3>
      <p class="sub">{t("rebase.subtitle", { base: baseLabel })}</p>
      <p class="help">{t("rebase.order")} {t("rebase.help")}</p>
    </header>

    <ol class="list" aria-label={t("rebase.list")}>
      {#each editor.rows as row, i (row.commit.sha)}
        <li class="item" class:dragging={dragging === i}>
          <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
          <div
            class="row {row.action}"
            class:selected={editor.selected === i}
            data-row={i}
            tabindex="0"
            role="group"
            aria-label={row.commit.summary}
            bind:this={rowElements[i]}
            onfocus={() => editor.select(i)}
            onclick={() => editor.select(i)}
          >
            <button
              class="grip"
              type="button"
              tabindex="-1"
              title={t("rebase.drag")}
              aria-label={t("rebase.drag")}
              onpointerdown={(e) => beginDrag(e, i)}
            >
              <svg viewBox="0 0 10 16" aria-hidden="true">
                <circle cx="3" cy="4" r="1.2" /><circle cx="7" cy="4" r="1.2" />
                <circle cx="3" cy="8" r="1.2" /><circle cx="7" cy="8" r="1.2" />
                <circle cx="3" cy="12" r="1.2" /><circle cx="7" cy="12" r="1.2" />
              </svg>
            </button>
            <select
              class="action {row.action}"
              value={row.action}
              title={actionHint(row.action)}
              aria-label={t("rebase.action")}
              disabled={busy}
              onchange={(e) => onSelectChange(i, e)}
            >
              {#each REBASE_ACTIONS as action (action)}
                <option value={action} title={actionHint(action)}>{actionLabel(action)}</option>
              {/each}
            </select>
            <code class="sha">{row.commit.shortSha}</code>
            <span class="summary" title={row.commit.summary}>{row.commit.summary}</span>
            {#if row.commit.pushed}
              <span class="pushed" title={t("rebase.pushed.title")}>{t("rebase.pushed")}</span>
            {/if}
            <span class="author">{row.commit.author}</span>
          </div>
          {#if editor.editsMessage(i)}
            <label class="message">
              <span>
                {row.action === "reword" ? t("rebase.message.reword") : t("rebase.message.squash")}
              </span>
              <textarea
                rows="4"
                spellcheck="false"
                value={editor.effectiveMessage(i)}
                oninput={(e) => editor.setMessage(i, (e.target as HTMLTextAreaElement).value)}
              ></textarea>
            </label>
          {/if}
        </li>
      {/each}
    </ol>

    <footer>
      <div class="status">
        <strong class="preview">
          {commitsLabel(editor.count)} → {commitsLabel(editor.after)}
        </strong>
        {#if problem && (problem !== "nothing" || !editor.changed)}
          <span class="problem" class:neutral={problem === "nothing"}>{problemText()}</span>
        {/if}
        {#if editor.rewritesPushed}
          <span class="problem">{t("rebase.rewritesPushed")}</span>
        {/if}
        {#if editor.plan.dirty}
          <label class="stash">
            <input type="checkbox" bind:checked={editor.autostash} />
            {t("rebase.autostash")}
          </label>
          {#if needsStash}
            <span class="problem">{t("rebase.autostash.required")}</span>
          {/if}
        {/if}
      </div>
      <div class="buttons">
        <button class="btn" disabled={!editor.changed || busy} onclick={() => editor.reset()}>
          {t("rebase.reset")}
        </button>
        <button class="btn" disabled={busy} onclick={closeRebaseEditor}>
          {t("dialog.cancel")}
        </button>
        <button
          class="btn primary"
          disabled={!canStart}
          onclick={() => void startRebase(path, editor)}
        >
          {t("rebase.start")}
        </button>
      </div>
    </footer>
  </div>
</div>

<style>
  .backdrop {
    animation: gp-fade-in 0.12s ease-out;
    position: fixed;
    inset: 0;
    z-index: 150;
    display: grid;
    place-items: center;
    background: rgba(5, 3, 15, 0.55);
  }
  .dialog {
    animation: gp-dialog-in 0.12s ease-out;
    display: flex;
    flex-direction: column;
    width: min(860px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
    font-size: calc(13px * var(--ui-scale, 1));
  }
  header {
    padding: 16px 20px 8px;
  }
  h3 {
    margin: 0 0 4px;
    font-size: calc(15px * var(--ui-scale, 1));
  }
  .sub,
  .help {
    margin: 0;
    color: var(--text-muted);
    line-height: 1.5;
  }
  .help {
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .list {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 8px 12px;
    overflow-y: auto;
    list-style: none;
  }
  .item {
    margin-bottom: 4px;
  }
  .item.dragging {
    opacity: 0.7;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 8px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: var(--surface-1);
    cursor: default;
  }
  .row:hover {
    background: var(--hover);
  }
  .row.selected {
    border-color: var(--accent);
  }
  .row:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -1px;
  }
  .row.squash,
  .row.fixup {
    margin-left: 22px;
  }
  .row.drop .summary,
  .row.drop .sha {
    text-decoration: line-through;
    opacity: 0.55;
  }
  .grip {
    display: grid;
    place-items: center;
    width: 18px;
    height: 24px;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--text-muted);
    cursor: grab;
    touch-action: none;
  }
  .grip svg {
    width: 10px;
    height: 16px;
    fill: currentColor;
  }
  .grip:hover {
    color: var(--text);
  }
  .action {
    width: 104px;
    padding: 3px 6px;
    border: 1px solid var(--border-strong);
    border-radius: 5px;
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
  }
  .action.reword {
    border-color: var(--accent);
    color: var(--accent);
  }
  .action.edit {
    border-color: var(--status-modified);
    color: var(--status-modified);
  }
  .action.squash,
  .action.fixup {
    border-color: var(--lane-4);
    color: var(--lane-4);
  }
  .action.drop {
    border-color: var(--status-deleted);
    color: var(--status-deleted);
  }
  .sha {
    flex-shrink: 0;
    color: var(--text-muted);
    font-family: var(--font-mono, monospace);
  }
  .summary {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pushed {
    flex-shrink: 0;
    padding: 0 6px;
    border: 1px solid var(--status-modified);
    border-radius: 8px;
    color: var(--status-modified);
    font-size: calc(11px * var(--ui-scale, 1));
  }
  .author {
    flex-shrink: 0;
    max-width: 140px;
    overflow: hidden;
    color: var(--text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .message {
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin: 4px 0 6px 52px;
    color: var(--text-muted);
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .message textarea {
    padding: 6px 8px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-1);
    color: var(--text);
    font: inherit;
    resize: vertical;
  }
  .message textarea:focus {
    border-color: var(--accent);
    outline: none;
  }
  footer {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 20px 16px;
    border-top: 1px solid var(--border);
  }
  .status {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .preview {
    font-size: calc(14px * var(--ui-scale, 1));
  }
  .problem {
    color: var(--status-modified);
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .problem.neutral {
    color: var(--text-muted);
  }
  .stash {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-muted);
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .buttons {
    display: flex;
    flex-shrink: 0;
    gap: 8px;
  }
  .btn {
    padding: 6px 14px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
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
    background: var(--accent);
    color: var(--accent-contrast);
    font-weight: 600;
  }
  .btn.primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  :global(body.dragging-rebase) {
    user-select: none;
    cursor: grabbing;
  }
</style>
