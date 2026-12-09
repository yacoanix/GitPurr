<script lang="ts">
  import { t, i18n, type Locale } from "$lib/i18n";
  import {
    AUTO_FETCH_OPTIONS,
    PULL_PREFS,
    prefs,
    type AutoFetchMinutes,
    type PullPref,
  } from "$lib/stores/prefs.svelte";
  import {
    closeSettings,
    setAutoFetch,
    setLanguage,
    setPullPref,
    setThemeChoice,
  } from "$lib/stores/settings.svelte";
  import { theme, type Theme } from "$lib/themes/theme.svelte";

  const THEMES: Theme[] = ["dark", "light"];
  const LANGUAGES: Locale[] = ["en", "es"];

  function onKeydown(event: KeyboardEvent): void {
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
    <h3 id="settings-title">{t("settings.title")}</h3>

    <label class="row">
      <span>{t("settings.theme")}</span>
      <select
        value={theme.current}
        onchange={(e) => setThemeChoice(e.currentTarget.value as Theme)}
      >
        {#each THEMES as option (option)}
          <option value={option}>{t(`theme.${option}`)}</option>
        {/each}
      </select>
    </label>

    <label class="row">
      <span>{t("settings.language")}</span>
      <select value={i18n.locale} onchange={(e) => setLanguage(e.currentTarget.value as Locale)}>
        {#each LANGUAGES as option (option)}
          <option value={option}>{t(`settings.language.${option}`)}</option>
        {/each}
      </select>
    </label>

    <label class="row">
      <span>{t("settings.autoFetch")}</span>
      <select
        value={prefs.autoFetchMinutes}
        onchange={(e) => setAutoFetch(Number(e.currentTarget.value) as AutoFetchMinutes)}
      >
        {#each AUTO_FETCH_OPTIONS as option (option)}
          <option value={option}>
            {option === 0
              ? t("settings.autoFetch.off")
              : t("settings.autoFetch.minutes", { n: option })}
          </option>
        {/each}
      </select>
    </label>

    <label class="row">
      <span>{t("settings.pullMode")}</span>
      <select
        value={prefs.pullMode}
        onchange={(e) => setPullPref(e.currentTarget.value as PullPref)}
      >
        {#each PULL_PREFS as option (option)}
          <option value={option}>{t(`settings.pullMode.${option}`)}</option>
        {/each}
      </select>
    </label>
    <p class="hint">{t("settings.pullMode.hint")}</p>

    <div class="actions">
      <button class="btn primary" onclick={closeSettings}>{t("settings.close")}</button>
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
  }
  .dialog {
    width: min(460px, calc(100vw - 32px));
    padding: 18px 20px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
  }
  h3 {
    margin: 0 0 14px;
    font-size: 15px;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 12px;
    font-size: 13px;
  }
  select {
    min-width: 190px;
    padding: 5px 8px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-1);
    color: var(--text);
    font: inherit;
    font-size: 13px;
  }
  select:focus {
    outline: 2px solid var(--accent);
    outline-offset: -1px;
  }
  .hint {
    margin: -4px 0 12px;
    font-size: 12px;
    color: var(--text-faint);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    margin-top: 16px;
  }
  .btn {
    padding: 6px 14px;
    border: 1px solid var(--accent);
    border-radius: 6px;
    background: var(--accent);
    color: var(--accent-contrast);
    font: inherit;
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
  }
  .btn:hover {
    background: var(--accent-hover);
  }
</style>
