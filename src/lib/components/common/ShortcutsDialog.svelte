<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import { closeShortcuts } from "#lib/stores/settings.svelte.ts";
  import {
    SHORTCUT_GROUPS,
    keyCaps,
    shortcutsByGroup,
    type Shortcut,
  } from "#lib/stores/shortcuts.ts";

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeShortcuts();
    }
  }

  /** Alternative bindings of a shortcut, each as a list of key caps. */
  function bindings(shortcut: Shortcut): string[][] {
    if (shortcut.display) {
      const [head, tail = ""] = shortcut.display.split("…");
      const caps = keyCaps(head);
      return [[...caps.slice(0, -1), `${caps[caps.length - 1]}…${tail}`]];
    }
    return shortcut.combos.map((combo) => keyCaps(combo));
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={closeShortcuts}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="shortcuts-title"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <h3 id="shortcuts-title">{t("shortcuts.title")}</h3>
    <div class="groups">
      {#each SHORTCUT_GROUPS as group (group)}
        <section>
          <h4>{t(`shortcuts.group.${group}`)}</h4>
          {#each shortcutsByGroup(group) as shortcut (shortcut.id)}
            <div class="item">
              <span class="label">{t(shortcut.label)}</span>
              <span class="keys">
                {#each bindings(shortcut) as caps, i (i)}
                  {#if i > 0}<span class="or">{t("shortcuts.or")}</span>{/if}
                  <span class="combo">
                    {#each caps as cap, j (j)}<kbd>{cap}</kbd>{/each}
                  </span>
                {/each}
              </span>
            </div>
          {/each}
        </section>
      {/each}
    </div>
    <div class="actions">
      <button class="btn" onclick={closeShortcuts}>{t("settings.close")}</button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 200;
    display: grid;
    place-items: center;
    background: rgba(5, 3, 15, 0.55);
    animation: gp-fade-in 0.12s ease-out;
  }
  .dialog {
    width: min(720px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    display: flex;
    flex-direction: column;
    padding: 18px 20px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
    animation: gp-dialog-in 0.12s ease-out;
  }
  h3 {
    margin: 0 0 12px;
    font-size: calc(15px * var(--ui-scale, 1));
  }
  .groups {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
    gap: 6px 28px;
    align-content: start;
  }
  h4 {
    margin: 10px 0 4px;
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 4px 0;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .keys {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .combo {
    display: inline-flex;
    gap: 3px;
  }
  .or {
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  kbd {
    min-width: 22px;
    padding: 1px 6px;
    border: 1px solid var(--border-strong);
    border-bottom-width: 2px;
    border-radius: 5px;
    background: var(--surface-1);
    color: var(--text);
    font-family: inherit;
    font-size: calc(11px * var(--ui-scale, 1));
    text-align: center;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    margin-top: 12px;
  }
  .btn {
    padding: 6px 14px;
    border: 1px solid var(--accent);
    border-radius: 6px;
    background: var(--accent);
    color: var(--accent-contrast);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    font-weight: 600;
    cursor: pointer;
  }
  .btn:hover {
    background: var(--accent-hover);
  }
</style>
