<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import type { RefScope } from "#lib/api/graph.ts";
  import { getFilter } from "#lib/stores/graphfilter.svelte.ts";
  import { activeParts, isFilterActive } from "#lib/stores/graphfilter.ts";
  import {
    changeScope,
    changeText,
    resetFilter,
    toggleHideRemotes,
  } from "#lib/stores/graphfilteractions.ts";
  import { promptGoTo, runGoToHead } from "#lib/stores/goto.ts";
  import { withHint } from "#lib/stores/shortcuts.ts";

  let { path }: { path: string } = $props();

  const filter = $derived(getFilter(path));
  const active = $derived(isFilterActive(filter));
  const parts = $derived(activeParts(filter));
  const summary = $derived(parts.map((p) => t(`filter.part.${p}`)).join(", "));

  // Local text state so typing is not overwritten while the debounced reload is pending.
  let author = $state("");
  let pathText = $state("");
  $effect(() => {
    author = getFilter(path).author;
    pathText = getFilter(path).path;
  });
</script>

<div class="filters" class:active role="toolbar" aria-label={t("filter.label")}>
  <label class="scope">
    <span>{t("filter.show")}</span>
    <select
      value={filter.scope}
      onchange={(e) => changeScope(path, e.currentTarget.value as RefScope)}
    >
      <option value="all">{t("filter.scope.all")}</option>
      <option value="current">{t("filter.scope.current")}</option>
      <option value="selected" disabled={filter.scope !== "selected"}>
        {t("filter.scope.selected")}
      </option>
    </select>
  </label>
  <button
    class="toggle"
    class:on={filter.hideRemotes}
    aria-pressed={filter.hideRemotes}
    title={t("filter.hideRemotes.title")}
    onclick={() => toggleHideRemotes(path)}
  >
    {t("filter.hideRemotes")}
  </button>
  <input
    class="text"
    type="text"
    placeholder={t("filter.author")}
    aria-label={t("filter.author")}
    bind:value={author}
    oninput={() => changeText(path, "author", author)}
    spellcheck="false"
  />
  <input
    class="text"
    type="text"
    placeholder={t("filter.path")}
    aria-label={t("filter.path")}
    bind:value={pathText}
    oninput={() => changeText(path, "path", pathText)}
    spellcheck="false"
  />
  {#if active}
    <span class="badge" title={summary}>{t("filter.active", { parts: summary })}</span>
    <button class="reset" onclick={() => resetFilter(path)}>{t("filter.reset")}</button>
  {/if}
  <span class="grow"></span>
  <button
    class="nav"
    title={withHint(t("goto.head"), "goHead")}
    onclick={() => void runGoToHead(path)}
  >
    {t("goto.head")}
  </button>
  <button
    class="nav"
    title={withHint(t("goto.title"), "goTo")}
    onclick={() => void promptGoTo(path)}
  >
    {t("goto.button")}
  </button>
</div>

<style>
  .filters {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 30px;
    padding: 3px 10px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .filters.active {
    border-bottom-color: var(--accent);
  }
  .scope {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  select,
  .text {
    height: 22px;
    padding: 0 6px;
    border: 1px solid var(--border);
    border-radius: 5px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
  }
  .text {
    width: 130px;
  }
  select:focus,
  .text:focus {
    outline: none;
    border-color: var(--accent);
  }
  button {
    height: 22px;
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: 5px;
    background: transparent;
    color: var(--text-muted);
    font: inherit;
    cursor: pointer;
    white-space: nowrap;
  }
  button:hover {
    background: var(--hover);
    color: var(--text);
  }
  .toggle.on {
    border-color: var(--accent);
    color: var(--accent);
  }
  .badge {
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 1px 8px;
    border-radius: 10px;
    background: var(--accent);
    color: var(--accent-contrast);
    font-weight: 600;
  }
  .reset {
    border-color: var(--accent);
    color: var(--accent);
  }
  .grow {
    flex: 1;
  }
</style>
