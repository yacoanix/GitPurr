<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import { closeSettings, SETTINGS_SECTIONS, settingsUi } from "#lib/stores/settings.svelte.ts";
  import AboutSection from "#lib/components/settings/AboutSection.svelte";
  import AiSection from "#lib/components/settings/AiSection.svelte";
  import AppearanceSection from "#lib/components/settings/AppearanceSection.svelte";
  import GeneralSection from "#lib/components/settings/GeneralSection.svelte";
  import GitSection from "#lib/components/settings/GitSection.svelte";
  import IntegrationsSection from "#lib/components/settings/IntegrationsSection.svelte";
  import ThemeEditor from "#lib/components/settings/ThemeEditor.svelte";

  function onKeydown(event: KeyboardEvent): void {
    // A nested dialog (connect account, confirm) handles its own Escape.
    if (document.querySelectorAll('[aria-modal="true"]').length > 1) return;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeSettings();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={closeSettings}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="settings-title"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <nav class="nav" aria-label={t("settings.title")}>
      <h3 id="settings-title">{t("settings.title")}</h3>
      {#each SETTINGS_SECTIONS as section (section)}
        <button
          class="nav-item"
          data-testid="settings-nav-{section}"
          class:active={settingsUi.section === section}
          aria-current={settingsUi.section === section ? "page" : undefined}
          onclick={() => (settingsUi.section = section)}
        >
          {t(`settings.section.${section}`)}
        </button>
      {/each}
    </nav>
    <section class="content">
      <h2>{t(`settings.section.${settingsUi.section}`)}</h2>
      <div class="scroll">
        {#if settingsUi.section === "general"}
          <GeneralSection />
        {:else if settingsUi.section === "appearance"}
          <AppearanceSection />
        {:else if settingsUi.section === "theme"}
          <ThemeEditor />
        {:else if settingsUi.section === "git"}
          <GitSection />
        {:else if settingsUi.section === "ai"}
          <AiSection />
        {:else if settingsUi.section === "integrations"}
          <IntegrationsSection />
        {:else}
          <AboutSection />
        {/if}
      </div>
      <div class="actions">
        <button class="btn primary" onclick={closeSettings}>{t("settings.close")}</button>
      </div>
    </section>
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
    display: flex;
    width: min(calc(1080px * var(--ui-scale, 1)), calc(100vw - 64px));
    height: min(calc(760px * var(--ui-scale, 1)), calc(100vh - 64px));
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
    overflow: hidden;
    animation: gp-dialog-in 0.12s ease-out;
  }
  .nav {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: calc(210px * var(--ui-scale, 1));
    padding: 16px 10px;
    background: var(--surface-1);
    border-right: 1px solid var(--border);
  }
  h3 {
    margin: 0 8px 12px;
    font-size: calc(15px * var(--ui-scale, 1));
  }
  .nav-item {
    padding: 7px 10px;
    border: none;
    border-left: 2px solid transparent;
    border-radius: 5px;
    background: transparent;
    color: var(--text-muted);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    text-align: left;
    cursor: pointer;
  }
  .nav-item:hover {
    background: var(--hover);
    color: var(--text);
  }
  .nav-item.active {
    background: var(--surface-3);
    border-left-color: var(--accent);
    color: var(--text);
  }
  .content {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    padding: 20px 28px 16px;
  }
  h2 {
    margin: 0 0 8px;
    font-size: calc(15px * var(--ui-scale, 1));
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding-right: 4px;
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
