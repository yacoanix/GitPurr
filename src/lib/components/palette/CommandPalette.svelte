<script lang="ts">
  import { onMount, tick } from "svelte";
  import { getRecentRepos, type RecentRepo } from "#lib/api/repo.ts";
  import { t } from "#lib/i18n/index.ts";
  import { actionEnv } from "#lib/stores/appactions.ts";
  import { closePalette, recordPaletteUse } from "#lib/stores/palette.svelte.ts";
  import { prefs } from "#lib/stores/prefs.svelte.ts";
  import { activeTab, repos } from "#lib/stores/repos.svelte.ts";
  import { resolveShortcut } from "#lib/stores/shortcuts.ts";
  import { segments } from "./fuzzy.ts";
  import { buildItems, type PaletteItem } from "./items.ts";
  import { runPaletteTarget } from "./run.ts";
  import { moveActive, searchItems } from "./search.ts";

  let query = $state("");
  let selected = $state(0);
  let recentRepos = $state.raw<RecentRepo[]>([]);
  let input = $state<HTMLInputElement>();
  let list = $state<HTMLDivElement>();

  const items = $derived.by(() => {
    const tab = activeTab();
    return buildItems({
      env: actionEnv(),
      tabs: repos.tabs.map((tb) => ({ id: tb.id, name: tb.info.name })),
      activeId: repos.activeId,
      refs: tab?.refs ?? null,
      remoteNames: (tab?.remotes ?? []).map((r) => r.name),
      recentRepos,
    });
  });
  const results = $derived(searchItems(items, query, prefs.paletteRecent));
  const active = $derived(Math.min(selected, Math.max(0, results.rows.length - 1)));

  onMount(() => {
    const previous = document.activeElement as HTMLElement | null;
    input?.focus();
    getRecentRepos().then(
      (repos) => (recentRepos = repos),
      () => {
        // The list is optional: everything else still works.
      },
    );
    return () => {
      if (previous?.isConnected) previous.focus();
    };
  });

  $effect(() => {
    const index = active;
    void results;
    void tick().then(() => {
      if (index === 0) list?.scrollTo({ top: 0 });
      else document.getElementById(`palette-option-${index}`)?.scrollIntoView({ block: "nearest" });
    });
  });

  async function run(item: PaletteItem): Promise<void> {
    recordPaletteUse(item.id);
    closePalette();
    // Focus goes back first, so a dialog opened by the action can take it.
    await tick();
    await runPaletteTarget(item.target);
  }

  function onKeydown(event: KeyboardEvent): void {
    // Nothing behind the palette reacts to the keyboard while it is open.
    event.stopPropagation();
    if (event.isComposing) return;
    const match = resolveShortcut(event, true);
    if (match?.shortcut.id === "commandPalette" || event.key === "Escape") {
      event.preventDefault();
      closePalette();
      return;
    }
    const next = event.shiftKey ? null : moveActive(event.key, active, results.rows.length);
    if (next !== null) {
      event.preventDefault();
      selected = next;
    } else if (event.key === "Enter") {
      event.preventDefault();
      const row = results.rows[active];
      if (row) void run(row.item);
    } else if (event.key === "Tab" || match) {
      // Focus stays in the input; app combos must not reach the webview (reload, find).
      event.preventDefault();
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={closePalette}>
  <div
    class="palette"
    data-testid="command-palette"
    role="dialog"
    aria-modal="true"
    aria-label={t("palette.title")}
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
    onmousedown={(e) => e.target !== input && e.preventDefault()}
    onkeydown={onKeydown}
  >
    <input
      bind:this={input}
      bind:value={query}
      oninput={() => (selected = 0)}
      type="text"
      role="combobox"
      aria-label={t("palette.title")}
      aria-expanded="true"
      aria-controls="palette-list"
      aria-autocomplete="list"
      aria-activedescendant={results.rows.length > 0 ? `palette-option-${active}` : undefined}
      placeholder={t("palette.placeholder")}
      autocomplete="off"
      spellcheck="false"
    />
    <div
      class="list"
      id="palette-list"
      role="listbox"
      aria-label={t("palette.title")}
      bind:this={list}
    >
      {#each results.sections as section (section.group)}
        <div role="group" aria-labelledby="palette-group-{section.group}">
          <div class="heading" id="palette-group-{section.group}" role="presentation">
            {t(`palette.group.${section.group}`)}
          </div>
          {#each section.rows as row (row.item.id)}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div
              class="option"
              class:active={row.index === active}
              id="palette-option-{row.index}"
              role="option"
              tabindex="-1"
              aria-selected={row.index === active}
              onpointermove={() => (selected = row.index)}
              onclick={() => void run(row.item)}
            >
              <span class="label">
                {#each segments(row.item.label, row.indices) as part, i (i)}
                  {#if part.match}<mark>{part.text}</mark>{:else}{part.text}{/if}
                {/each}
              </span>
              <span class="detail" title={row.item.detail}>{row.item.detail ?? ""}</span>
              {#if row.item.hint}<kbd>{row.item.hint}</kbd>{/if}
            </div>
          {/each}
        </div>
      {/each}
    </div>
    {#if results.rows.length === 0}
      <p class="note" role="status">{t("palette.empty")}</p>
    {:else if results.hidden > 0}
      <p class="note" role="status">{t("palette.more", { n: results.hidden })}</p>
    {/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 200;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: min(12vh, 96px);
    background: rgba(5, 3, 15, 0.55);
    animation: gp-fade-in 0.12s ease-out;
  }
  .palette {
    display: flex;
    flex-direction: column;
    width: min(calc(620px * var(--ui-scale, 1)), calc(100vw - 32px));
    max-height: min(calc(480px * var(--ui-scale, 1)), 72vh);
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
    overflow: hidden;
    animation: gp-dialog-in 0.12s ease-out;
  }
  input {
    flex-shrink: 0;
    padding: 12px 16px;
    border: none;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
    color: var(--text);
    font: inherit;
    font-size: calc(14px * var(--ui-scale, 1));
    outline: none;
  }
  input:focus-visible {
    border-bottom-color: var(--accent);
  }
  .list {
    min-height: 0;
    overflow-y: auto;
    padding: 0 6px;
  }
  .list:not(:empty) {
    padding-bottom: 6px;
  }
  .heading {
    padding: 10px 10px 4px;
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .option {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: var(--row-h, 32px);
    padding: 4px 10px;
    border-radius: 6px;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
    scroll-margin: 4px;
  }
  .option.active {
    background: var(--surface-3);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: pre;
  }
  mark {
    background: transparent;
    color: var(--accent);
    font-weight: 700;
  }
  .detail {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: right;
    color: var(--text-muted);
    font-size: calc(12px * var(--ui-scale, 1));
  }
  kbd {
    flex-shrink: 0;
    padding: 1px 6px;
    border: 1px solid var(--border-strong);
    border-bottom-width: 2px;
    border-radius: 5px;
    background: var(--surface-1);
    color: var(--text-muted);
    font-family: inherit;
    font-size: calc(11px * var(--ui-scale, 1));
  }
  .note {
    margin: 0;
    padding: 8px 16px;
    border-top: 1px solid var(--border);
    color: var(--text-muted);
    font-size: calc(12px * var(--ui-scale, 1));
  }
</style>
