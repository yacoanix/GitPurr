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
    setAutoCheckUpdates,
    setAutoFetch,
    setConfirmDestructive,
    setFetchPrune,
    setLanguage,
    setOpenLastTabs,
    setPullPref,
  } from "$lib/stores/settings.svelte";
  import SettingsRow from "./SettingsRow.svelte";

  const LANGUAGES: Locale[] = ["en", "es"];
</script>

<SettingsRow label={t("settings.language")}>
  <select value={i18n.locale} onchange={(e) => setLanguage(e.currentTarget.value as Locale)}>
    {#each LANGUAGES as option (option)}
      <option value={option}>{t(`settings.language.${option}`)}</option>
    {/each}
  </select>
</SettingsRow>

<SettingsRow label={t("settings.openLastTabs")} hint={t("settings.openLastTabs.hint")}>
  <input
    type="checkbox"
    checked={prefs.openLastTabs}
    onchange={(e) => setOpenLastTabs(e.currentTarget.checked)}
  />
</SettingsRow>

<SettingsRow label={t("settings.autoFetch")}>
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
</SettingsRow>

<SettingsRow label={t("settings.fetchPrune")} hint={t("settings.fetchPrune.hint")}>
  <input
    type="checkbox"
    checked={prefs.fetchPrune}
    onchange={(e) => setFetchPrune(e.currentTarget.checked)}
  />
</SettingsRow>

<SettingsRow label={t("settings.pullMode")} hint={t("settings.pullMode.hint")}>
  <select value={prefs.pullMode} onchange={(e) => setPullPref(e.currentTarget.value as PullPref)}>
    {#each PULL_PREFS as option (option)}
      <option value={option}>{t(`settings.pullMode.${option}`)}</option>
    {/each}
  </select>
</SettingsRow>

<SettingsRow label={t("settings.confirmDestructive")} hint={t("settings.confirmDestructive.hint")}>
  <input
    type="checkbox"
    checked={prefs.confirmDestructive}
    onchange={(e) => setConfirmDestructive(e.currentTarget.checked)}
  />
</SettingsRow>

<SettingsRow label={t("settings.autoCheckUpdates")} hint={t("settings.autoCheckUpdates.hint")}>
  <input
    type="checkbox"
    checked={prefs.autoCheckUpdates}
    onchange={(e) => setAutoCheckUpdates(e.currentTarget.checked)}
  />
</SettingsRow>
