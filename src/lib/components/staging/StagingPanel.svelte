<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import type { FileChange } from "#lib/api/diff.ts";
  import Spinner from "#lib/components/common/Spinner.svelte";
  import ConfirmDialog from "#lib/components/common/ConfirmDialog.svelte";
  import FileList from "#lib/components/diff/FileList.svelte";
  import { actionTargets, applyClick, orderedPaths } from "#lib/components/diff/multiselect.ts";
  import { prefs } from "#lib/stores/prefs.svelte.ts";
  import { showContextMenu } from "#lib/stores/menuactions.ts";
  import { getRepoOps } from "#lib/stores/ops.svelte.ts";
  import { getRepoStatus } from "#lib/stores/status.svelte.ts";
  import CommitBox from "./CommitBox.svelte";
  import DiscardAllDialog from "./DiscardAllDialog.svelte";
  import { summarizeChanges } from "./discardall";

  let { path }: { path: string } = $props();

  const status = $derived(getRepoStatus(path));
  const ops = $derived(getRepoOps(path));
  const unstaged = $derived(status.unstaged);
  const staged = $derived(status.staged);
  const sel = $derived(status.selection);

  let anchorUnstaged = $state<string | null>(null);
  let anchorStaged = $state<string | null>(null);
  let pendingDiscard = $state.raw<FileChange[] | null>(null);
  let discardAllOpen = $state(false);
  const summary = $derived(summarizeChanges(unstaged, staged));

  function onClick(side: "staged" | "unstaged", file: string, event: MouseEvent): void {
    const isStaged = side === "staged";
    const files = isStaged ? staged : unstaged;
    const mods = { ctrl: event.ctrlKey || event.metaKey, shift: event.shiftKey };
    const next = applyClick(
      orderedPaths(files, prefs.fileView),
      {
        checked: isStaged ? status.checkedStaged : status.checkedUnstaged,
        anchor: isStaged ? anchorStaged : anchorUnstaged,
      },
      file,
      mods,
    );
    if (isStaged) {
      status.checkedStaged = next.checked;
      anchorStaged = next.anchor;
    } else {
      status.checkedUnstaged = next.checked;
      anchorUnstaged = next.anchor;
    }
    if (!mods.ctrl && !mods.shift) void status.selectFile(file, isStaged);
  }

  function targets(side: "staged" | "unstaged", file: string): FileChange[] {
    return side === "staged"
      ? actionTargets(staged, status.checkedStaged, file)
      : actionTargets(unstaged, status.checkedUnstaged, file);
  }

  function stage(file: string): void {
    void status.stage(targets("unstaged", file));
  }

  function unstage(file: string): void {
    void status.unstage(targets("staged", file));
  }

  /** Right click on a working tree file: history and blame as of HEAD. */
  function fileMenu(file: FileChange, event: MouseEvent, side: "staged" | "unstaged"): void {
    // HEAD knows a staged rename under its old path.
    const filePath = file.status === "renamed" ? (file.oldPath ?? file.path) : file.path;
    // An unstaged addition is a file git does not know yet: it can be ignored.
    const untracked = side === "unstaged" && file.status === "added" && !file.submodule;
    showContextMenu(event, path, {
      type: "file",
      filePath,
      status: file.status,
      sha: null,
      untracked,
    });
  }

  function askDiscard(files: FileChange[]): void {
    if (!prefs.confirmDestructive) {
      void status.discard(files);
      return;
    }
    pendingDiscard = files;
  }

  function confirmDiscard(): void {
    const files = pendingDiscard;
    pendingDiscard = null;
    if (files) void status.discard(files);
  }

  const discardMessage = $derived.by(() => {
    const files = pendingDiscard ?? [];
    return files.length === 1
      ? t("discard.message.one", { name: files[0].path })
      : t("discard.message", { count: files.length });
  });
</script>

{#snippet unstagedActions(file: FileChange)}
  <button
    class="mini"
    title={t("staging.stage")}
    aria-label={t("staging.stage")}
    onclick={(e) => {
      e.stopPropagation();
      stage(file.path);
    }}
  >
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M8 3v10M3 8h10" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
    </svg>
  </button>
  <button
    class="mini danger"
    title={t("staging.discard")}
    aria-label={t("staging.discard")}
    onclick={(e) => {
      e.stopPropagation();
      askDiscard(targets("unstaged", file.path));
    }}
  >
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M3.5 4.5h9M6.5 4.5V3h3v1.5M5 4.5l.5 8h5l.5-8"
        stroke="currentColor"
        stroke-width="1.4"
        stroke-linecap="round"
        stroke-linejoin="round"
        fill="none"
      />
    </svg>
  </button>
{/snippet}

{#snippet stagedActions(file: FileChange)}
  <button
    class="mini"
    title={t("staging.unstage")}
    aria-label={t("staging.unstage")}
    onclick={(e) => {
      e.stopPropagation();
      unstage(file.path);
    }}
  >
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M3 8h10" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
    </svg>
  </button>
{/snippet}

<div class="staging">
  <div class="lists">
    <div class="top">
      <h2>{t("staging.title")}</h2>
      <button
        class="discard-all"
        disabled={summary.total === 0 || ops.busy}
        title={t("discardAll.tooltip")}
        aria-label={t("discardAll.button")}
        onclick={() => (discardAllOpen = true)}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path
            d="M3.5 4.5h9M6.5 4.5V3h3v1.5M5 4.5l.5 8h5l.5-8"
            stroke="currentColor"
            stroke-width="1.4"
            stroke-linecap="round"
            stroke-linejoin="round"
            fill="none"
          />
        </svg>
        {t("discardAll.button")}
      </button>
    </div>

    {#if status.conflicted.length > 0}
      <section class="conflicts">
        <div class="head">
          <h3>{t("staging.conflicted", { count: status.conflicted.length })}</h3>
        </div>
        <p class="note">{t("staging.conflictedNote")}</p>
        <ul>
          {#each status.conflicted as file (file)}
            <li title={file} class:open={ops.conflictFile === file}>
              <span class="cbadge">!</span>
              <button class="cpath" onclick={() => void ops.openConflict(file)}>{file}</button>
              <span class="cactions">
                <button
                  class="cbtn"
                  disabled={ops.busy}
                  title={t("conflict.useOurs")}
                  onclick={() => void ops.resolveWith(file, "ours")}
                >
                  {t("conflict.ours.short")}
                </button>
                <button
                  class="cbtn"
                  disabled={ops.busy}
                  title={t("conflict.useTheirs")}
                  onclick={() => void ops.resolveWith(file, "theirs")}
                >
                  {t("conflict.theirs.short")}
                </button>
                <button
                  class="cbtn"
                  disabled={ops.busy}
                  title={t("conflict.markResolved")}
                  onclick={() => void ops.markResolved([file])}
                >
                  ✓
                </button>
              </span>
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    <section>
      <div class="head">
        <h3>{t("staging.unstaged", { count: unstaged.length })}</h3>
        <button
          class="all"
          disabled={unstaged.length === 0}
          aria-busy={status.pendingKind === "stageAll"}
          onclick={() => void status.stageAllFiles()}
        >
          {#if status.pendingKind === "stageAll"}<Spinner size={10} />{/if}
          {t("staging.stageAll")}
        </button>
      </div>
      {#if status.checkedUnstaged.size > 1}
        <div class="bulk">
          <button
            onclick={() =>
              void status.stage(unstaged.filter((f) => status.checkedUnstaged.has(f.path)))}
          >
            {t("staging.stageSelected", { count: status.checkedUnstaged.size })}
          </button>
          <button
            class="danger"
            onclick={() => askDiscard(unstaged.filter((f) => status.checkedUnstaged.has(f.path)))}
          >
            {t("staging.discardSelected", { count: status.checkedUnstaged.size })}
          </button>
        </div>
      {/if}
      {#if unstaged.length === 0}
        <p class="hint">{t("staging.noUnstaged")}</p>
      {:else}
        <FileList
          files={unstaged}
          selected={sel && !sel.staged ? sel.path : null}
          checked={status.checkedUnstaged}
          onselect={(file, e) => onClick("unstaged", file, e)}
          ondblclick={stage}
          oncontext={(f, e) => fileMenu(f, e, "unstaged")}
          actions={unstagedActions}
        />
      {/if}
    </section>

    <section>
      <div class="head">
        <h3>{t("staging.staged", { count: staged.length })}</h3>
        <button
          class="all"
          disabled={staged.length === 0}
          aria-busy={status.pendingKind === "unstageAll"}
          onclick={() => void status.unstageAllFiles()}
        >
          {#if status.pendingKind === "unstageAll"}<Spinner size={10} />{/if}
          {t("staging.unstageAll")}
        </button>
      </div>
      {#if status.checkedStaged.size > 1}
        <div class="bulk">
          <button
            onclick={() =>
              void status.unstage(staged.filter((f) => status.checkedStaged.has(f.path)))}
          >
            {t("staging.unstageSelected", { count: status.checkedStaged.size })}
          </button>
        </div>
      {/if}
      {#if staged.length === 0}
        <p class="hint">{t("staging.noStaged")}</p>
      {:else}
        <FileList
          files={staged}
          selected={sel?.staged ? sel.path : null}
          checked={status.checkedStaged}
          showToggle={false}
          onselect={(file, e) => onClick("staged", file, e)}
          ondblclick={unstage}
          oncontext={(f, e) => fileMenu(f, e, "staged")}
          actions={stagedActions}
        />
      {/if}
    </section>
  </div>

  <CommitBox {path} />
</div>

{#if discardAllOpen}
  <DiscardAllDialog
    {summary}
    inProgress={ops.inProgress}
    onconfirm={(includeUntracked) => {
      discardAllOpen = false;
      void ops.discardAll(includeUntracked);
    }}
    oncancel={() => (discardAllOpen = false)}
  />
{/if}

<ConfirmDialog
  open={pendingDiscard !== null}
  title={t("discard.title")}
  message={discardMessage}
  confirmLabel={t("staging.discard")}
  danger
  onconfirm={confirmDiscard}
  oncancel={() => (pendingDiscard = null)}
/>

<style>
  .staging {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .lists {
    flex: 1;
    min-height: 0;
    padding: 14px 14px 8px;
    overflow-y: auto;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 10px;
  }
  .discard-all {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    flex-shrink: 0;
    white-space: nowrap;
    padding: 2px 9px;
    border: 1px solid var(--status-deleted);
    border-radius: 6px;
    background: transparent;
    color: var(--status-deleted);
    font: inherit;
    font-size: calc(11.5px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .discard-all svg {
    width: 13px;
    height: 13px;
  }
  .discard-all:hover:not(:disabled) {
    background: var(--status-deleted);
    color: var(--accent-contrast);
  }
  .discard-all:disabled {
    opacity: 0.4;
    cursor: default;
  }
  h2 {
    margin: 0;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  section {
    margin-bottom: 14px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 4px;
  }
  h3 {
    margin: 0;
    font-size: calc(12px * var(--ui-scale, 1));
    font-weight: 600;
    color: var(--text);
  }
  .all {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--accent);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .all:hover:not(:disabled) {
    background: var(--hover);
  }
  .all:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .hint {
    margin: 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .bulk {
    display: flex;
    gap: 6px;
    margin-bottom: 4px;
  }
  .bulk button {
    padding: 2px 8px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--accent);
    font: inherit;
    font-size: calc(11.5px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .bulk button.danger {
    color: var(--diff-del-fg);
  }
  .bulk button:hover {
    background: var(--hover);
  }
  .mini {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    padding: 0;
    border: none;
    border-radius: 4px;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .mini:hover {
    background: var(--hover);
    color: var(--accent);
  }
  .mini.danger:hover {
    color: var(--diff-del-fg);
  }
  .mini svg {
    width: 14px;
    height: 14px;
  }
  .conflicts .note {
    margin: 0 0 4px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--status-modified);
  }
  .conflicts ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .conflicts li {
    display: flex;
    align-items: center;
    gap: 7px;
    min-height: 24px;
    padding: 2px 6px;
    font-size: calc(12.5px * var(--ui-scale, 1));
  }
  .cbadge {
    flex-shrink: 0;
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
  .conflicts li.open {
    background: var(--surface-3);
    border-radius: 4px;
  }
  .cactions {
    flex-shrink: 0;
    display: flex;
    gap: 3px;
  }
  .cbtn {
    padding: 1px 7px;
    border: 1px solid var(--border-strong);
    border-radius: 5px;
    background: transparent;
    color: var(--accent);
    font: inherit;
    font-size: calc(11px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .cbtn:hover:not(:disabled) {
    background: var(--hover);
  }
  .cbtn:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .cpath {
    flex: 1;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
