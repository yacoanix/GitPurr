<script lang="ts">
  import { t, i18n, type Locale } from "#lib/i18n/index.ts";
  import { open } from "@tauri-apps/plugin-dialog";
  import {
    AUTO_FETCH_OPTIONS,
    CLONE_PROTOCOLS,
    PULL_PREFS,
    prefs,
    type AutoFetchMinutes,
    type CloneProtocolPref,
    type PullPref,
  } from "#lib/stores/prefs.svelte.ts";
  import {
    setAutoCheckUpdates,
    setAutoFetch,
    setCloneFolder,
    setCloneProtocol,
    setConfirmDestructive,
    setFetchPrune,
    setPullAutostash,
    setLanguage,
    setOpenLastTabs,
    setPullPref,
  } from "#lib/stores/settings.svelte.ts";
  import SettingsRow from "./SettingsRow.svelte";

  const LANGUAGES: Locale[] = ["en", "es"];

  async function browseCloneFolder(): Promise<void> {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") setCloneFolder(picked);
  }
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

<SettingsRow label={t("settings.cloneFolder")} hint={t("settings.cloneFolder.hint")}>
  <div class="folder">
    <input
      value={prefs.cloneFolder}
      placeholder={t("settings.cloneFolder.placeholder")}
      spellcheck="false"
      autocomplete="off"
      onchange={(e) => setCloneFolder(e.currentTarget.value)}
    />
    <button class="browse" onclick={() => void browseCloneFolder()}>{t("worktree.browse")}</button>
  </div>
</SettingsRow>

<SettingsRow label={t("settings.cloneProtocol")} hint={t("settings.cloneProtocol.hint")}>
  <select
    value={prefs.cloneProtocol}
    onchange={(e) => setCloneProtocol(e.currentTarget.value as CloneProtocolPref)}
  >
    {#each CLONE_PROTOCOLS as option (option)}
      <option value={option}>{t(`settings.cloneProtocol.${option}`)}</option>
    {/each}
  </select>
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

<SettingsRow label={t("settings.pullAutostash")} hint={t("settings.pullAutostash.hint")}>
  <input
    type="checkbox"
    checked={prefs.pullAutostash}
    onchange={(e) => setPullAutostash(e.currentTarget.checked)}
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

<style>
  .folder {
    display: flex;
    gap: 6px;
  }
  .folder input {
    width: 220px;
  }
  .browse {
    padding: 4px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .browse:hover {
    background: var(--hover);
  }
</style>
