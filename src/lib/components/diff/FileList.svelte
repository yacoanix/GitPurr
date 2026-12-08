<script lang="ts">
  import { t } from "$lib/i18n";
  import type { FileChange } from "$lib/api/diff";
  import { prefs, savePrefs } from "$lib/stores/prefs.svelte";
  import StatusBadge from "./StatusBadge.svelte";
  import { buildTree, flattenTree, splitPath } from "./tree";

  interface Props {
    files: FileChange[];
    selected: string | null;
    onselect: (path: string) => void;
  }

  let { files, selected, onselect }: Props = $props();

  let collapsed = $state.raw<ReadonlySet<string>>(new Set());
  const rows = $derived(flattenTree(buildTree(files), collapsed));

  function toggleDir(path: string): void {
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    const next = new Set(collapsed);
    if (!next.delete(path)) next.add(path);
    collapsed = next;
  }

  function setView(view: "list" | "tree"): void {
    prefs.fileView = view;
    savePrefs();
  }
</script>

{#snippet counts(file: FileChange)}
  {#if !file.isBinary}
    <span class="counts">
      <span class="plus">+{file.additions}</span><span class="minus">−{file.deletions}</span>
    </span>
  {/if}
{/snippet}

<div class="files">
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

  {#if prefs.fileView === "list"}
    <ul>
      {#each files as file (file.path)}
        {@const { dir, name } = splitPath(file.path)}
        <li>
          <button
            class="item"
            class:selected={selected === file.path}
            title={file.oldPath ? `${file.oldPath} → ${file.path}` : file.path}
            onclick={() => onselect(file.path)}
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
              class:selected={selected === node.path}
              style:padding-left="{6 + depth * 14}px"
              title={node.file.oldPath ? `${node.file.oldPath} → ${node.file.path}` : node.path}
              onclick={() => onselect(node.path)}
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
          {/if}
        </li>
      {/each}
    </ul>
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
    font-size: 12.5px;
    text-align: left;
    cursor: pointer;
  }
  .item:hover {
    background: var(--hover);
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
    font-size: 11px;
  }
  .plus {
    color: var(--diff-add-fg);
  }
  .minus {
    color: var(--diff-del-fg);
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
