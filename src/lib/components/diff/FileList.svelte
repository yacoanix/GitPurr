<script lang="ts">
  import type { Snippet } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import type { FileChange } from "#lib/api/diff.ts";
  import { prefs, savePrefs } from "#lib/stores/prefs.svelte.ts";
  import StatusBadge from "./StatusBadge.svelte";
  import { rangeLabel } from "./submodule";
  import {
    FILE_LIST_LIMIT,
    buildTree,
    capList,
    flattenTree,
    neighborIndex,
    splitPath,
  } from "./tree";

  interface Props {
    files: FileChange[];
    selected: string | null;
    onselect: (path: string, event: MouseEvent) => void;
    /** Extra highlighted paths (multi-selection). */
    checked?: ReadonlySet<string>;
    ondblclick?: (path: string) => void;
    /** Right click on a file row. */
    oncontext?: (file: FileChange, event: MouseEvent) => void;
    /** Buttons shown on hover at the end of each file row. */
    actions?: Snippet<[FileChange]>;
    showToggle?: boolean;
  }

  let {
    files,
    selected,
    onselect,
    checked,
    ondblclick,
    oncontext,
    actions,
    showToggle = true,
  }: Props = $props();

  let collapsed = $state.raw<ReadonlySet<string>>(new Set());
  const allRows = $derived(flattenTree(buildTree(files), collapsed));

  // "Show all" applies to the current list only; a new list starts capped again.
  let expandedFor = $state.raw<FileChange[] | null>(null);
  const showAll = $derived(expandedFor === files);
  const listCap = $derived(capList(files, FILE_LIST_LIMIT, showAll));
  const treeCap = $derived(capList(allRows, FILE_LIST_LIMIT, showAll));
  const hidden = $derived(prefs.fileView === "list" ? listCap.hidden : treeCap.hidden);
  const rows = $derived(treeCap.visible);

  function toggleDir(path: string): void {
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    const next = new Set(collapsed);
    if (!next.delete(path)) next.add(path);
    collapsed = next;
  }

  /** Up / Down move to the previous / next file and select it, which updates the preview. */
  function onKeydown(event: KeyboardEvent): void {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const current =
      event.target instanceof HTMLElement ? event.target.closest("button.item") : null;
    if (!current || current.classList.contains("dirrow")) return;
    const items = [
      ...(event.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>("button.item"),
    ].filter((el) => !el.classList.contains("dirrow"));
    const next = neighborIndex(
      items.indexOf(current as HTMLButtonElement),
      event.key === "ArrowUp" ? -1 : 1,
      items.length,
    );
    if (next < 0) return;
    event.preventDefault();
    items[next].focus();
    items[next].click();
  }

  function setView(view: "list" | "tree"): void {
    prefs.fileView = view;
    savePrefs();
  }
</script>

{#snippet counts(file: FileChange)}
  {#if file.submodule}
    <span class="sub" title={t("submodule.entry")}>{rangeLabel(file.submodule)}</span>
  {:else if !file.isBinary}
    <span class="counts">
      <span class="plus">+{file.additions}</span><span class="minus">−{file.deletions}</span>
    </span>
  {/if}
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="files" role="group" onkeydown={onKeydown}>
  {#if showToggle}
    <div class="toggle" role="group">
      <button
        class:active={prefs.fileView === "list"}
        title={t("detail.filesView.list")}
        aria-label={t("detail.filesView.list")}
        aria-pressed={prefs.fileView === "list"}
        onclick={() => setView("list")}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path
            d="M3 4h10M3 8h10M3 12h10"
            stroke="currentColor"
            stroke-width="1.5"
            stroke-linecap="round"
            fill="none"
          />
        </svg>
      </button>
      <button
        class:active={prefs.fileView === "tree"}
        title={t("detail.filesView.tree")}
        aria-label={t("detail.filesView.tree")}
        aria-pressed={prefs.fileView === "tree"}
        onclick={() => setView("tree")}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path
            d="M3 3v10M3 5h3M3 11h3M8 5h5M8 11h5"
            stroke="currentColor"
            stroke-width="1.5"
            stroke-linecap="round"
            fill="none"
          />
        </svg>
      </button>
    </div>
  {/if}

  {#if prefs.fileView === "list"}
    <ul>
      {#each listCap.visible as file (file.path)}
        {@const { dir, name } = splitPath(file.path)}
        <li>
          <button
            class="item"
            data-testid="file-item"
            class:selected={selected === file.path}
            class:checked={checked?.has(file.path)}
            title={file.oldPath ? `${file.oldPath} → ${file.path}` : file.path}
            onclick={(e) => onselect(file.path, e)}
            ondblclick={() => ondblclick?.(file.path)}
            oncontextmenu={(e) => oncontext?.(file, e)}
          >
            <StatusBadge status={file.status} />
            <span class="path">
              {#if file.oldPath}
                <span class="dir">{file.oldPath} → </span>
              {/if}
              <span class="dir">{dir}</span><span class="name">{name}</span>
            </span>
            {@render counts(file)}
          </button>
          {#if actions}<span class="actions">{@render actions(file)}</span>{/if}
        </li>
      {/each}
    </ul>
  {:else}
    <ul>
      {#each rows as { node, depth } (node.path + node.type)}
        <li>
          {#if node.type === "dir"}
            <button
              class="item dirrow"
              style:padding-left="{6 + depth * 14}px"
              aria-expanded={!collapsed.has(node.path)}
              onclick={() => toggleDir(node.path)}
            >
              <svg class="chev" class:open={!collapsed.has(node.path)} viewBox="0 0 16 16">
                <path
                  d="M6 4l4 4-4 4"
                  stroke="currentColor"
                  stroke-width="1.6"
                  fill="none"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                />
              </svg>
              <span class="path"><span class="dir">{node.name}</span></span>
            </button>
          {:else}
            <button
              class="item"
              data-testid="file-item"
              class:selected={selected === node.path}
              class:checked={checked?.has(node.path)}
              style:padding-left="{6 + depth * 14}px"
              title={node.file.oldPath ? `${node.file.oldPath} → ${node.file.path}` : node.path}
              onclick={(e) => onselect(node.path, e)}
              ondblclick={() => ondblclick?.(node.path)}
              oncontextmenu={(e) => oncontext?.(node.file, e)}
            >
              <StatusBadge status={node.file.status} />
              <span class="path">
                {#if node.file.oldPath}
                  <span class="dir">{splitPath(node.file.oldPath).name} → </span>
                {/if}
                <span class="name">{node.name}</span>
              </span>
              {@render counts(node.file)}
            </button>
            {#if actions}<span class="actions">{@render actions(node.file)}</span>{/if}
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if hidden > 0}
    <button class="more" onclick={() => (expandedFor = files)}>
      {t("detail.files.showAll", { count: hidden })}
    </button>
  {/if}
</div>

<style>
  .files {
    position: relative;
  }
  .toggle {
    display: flex;
    justify-content: flex-end;
    gap: 2px;
    margin-bottom: 4px;
  }
  .toggle button {
    display: grid;
    place-items: center;
    width: 24px;
    height: 22px;
    padding: 0;
    border: none;
    border-radius: 5px;
    background: transparent;
    color: var(--text-faint);
    cursor: pointer;
  }
  .toggle button:hover {
    background: var(--hover);
  }
  .toggle button.active {
    background: var(--surface-3);
    color: var(--accent);
  }
  .toggle svg {
    width: 14px;
    height: 14px;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    min-height: 26px;
    padding: 2px 6px;
    border: none;
    border-radius: 5px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(12.5px * var(--ui-scale, 1));
    text-align: left;
    cursor: pointer;
  }
  .item:hover {
    background: var(--hover);
  }
  .item.checked {
    background: var(--surface-3);
  }
  .item {
    user-select: none;
  }
  li {
    position: relative;
  }
  .actions {
    position: absolute;
    top: 50%;
    right: 4px;
    display: none;
    gap: 2px;
    padding: 1px;
    border-radius: 5px;
    background: var(--surface-3);
    transform: translateY(-50%);
  }
  li:hover .actions,
  li:focus-within .actions {
    display: flex;
  }
  .item.selected {
    background: var(--surface-3);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dir {
    color: var(--text-faint);
  }
  .name {
    font-weight: 600;
  }
  .counts {
    flex-shrink: 0;
    display: inline-flex;
    gap: 5px;
    font-family: "JetBrains Mono", "Cascadia Code", Consolas, "Ubuntu Mono", monospace;
    font-size: calc(11px * var(--ui-scale, 1));
  }
  .sub {
    flex-shrink: 0;
    padding: 0 5px;
    border-radius: 8px;
    background: var(--surface-3);
    color: var(--accent-2);
    font-family: "JetBrains Mono", "Cascadia Code", Consolas, "Ubuntu Mono", monospace;
    font-size: calc(10.5px * var(--ui-scale, 1));
    line-height: 16px;
  }
  .plus {
    color: var(--diff-add-fg);
  }
  .minus {
    color: var(--diff-del-fg);
  }
  .more {
    width: 100%;
    margin-top: 4px;
    padding: 5px 8px;
    border: 1px dashed var(--border-strong);
    border-radius: 5px;
    background: transparent;
    color: var(--accent);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .more:hover {
    background: var(--hover);
  }
  .chev {
    flex-shrink: 0;
    width: 14px;
    height: 14px;
    color: var(--text-faint);
    transition: transform 0.12s ease;
  }
  .chev.open {
    transform: rotate(90deg);
  }
</style>
