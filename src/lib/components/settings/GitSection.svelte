<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "$lib/i18n";
  import { errorMessage } from "$lib/api/repo";
  import { open } from "@tauri-apps/plugin-dialog";
  import {
    gitIdentity,
    gitVersion,
    setGitPath,
    type GitIdentity,
    type GitVersion,
  } from "$lib/api/system";
  import { recheckGit } from "$lib/stores/firstrun.svelte";
  import { TEXT_ENCODING_IDS, isTextEncodingId, type TextEncodingId } from "$lib/api/encoding";
  import { repoEncoding } from "$lib/stores/encoding.svelte";
  import { prefs } from "$lib/stores/prefs.svelte";
  import { activeTab } from "$lib/stores/repos.svelte";
  import { setRepoEncoding, setTextEncoding } from "$lib/stores/settings.svelte";
  import SettingsRow from "./SettingsRow.svelte";

  let version = $state<GitVersion | null>(null);
  let identity = $state<GitIdentity | null>(null);
  let error = $state<string | null>(null);
  const tab = $derived(activeTab());
  const none = $derived(t("settings.git.notSet"));

  async function apply(path: string | null): Promise<void> {
    try {
      version = await setGitPath(path);
      error = null;
      void recheckGit();
    } catch (e) {
      error = t("settings.git.pathError", { error: errorMessage(e) });
    }
  }

  async function choose(): Promise<void> {
    const picked = await open({
      multiple: false,
      directory: false,
      title: t("nogit.pickTitle"),
    });
    if (typeof picked === "string") await apply(picked);
  }

  onMount(async () => {
    try {
      version = await gitVersion();
    } catch (e) {
      error = errorMessage(e);
    }
    try {
      identity = await gitIdentity(tab?.id ?? null);
    } catch {
      identity = null;
    }
  });
</script>

<h4>{t("settings.git.executable")}</h4>
{#if error}
  <p class="error">{error}</p>
{/if}
{#if version}
  <SettingsRow label={t("settings.git.path")}>
    <code title={version.path}>{version.path}</code>
  </SettingsRow>
  <SettingsRow label={t("settings.git.version")}>
    <code>{version.version}</code>
  </SettingsRow>
  {#if !version.meetsMinimum}
    <p class="error">{t("settings.git.outdated", { min: version.minVersion })}</p>
  {/if}
{:else if !error}
  <p class="hint">{t("status.loading")}</p>
{/if}
<SettingsRow label={t("settings.git.custom")}>
  <code title={version?.customPath ?? ""}>
    {version?.customPath ?? t("settings.git.automatic")}
  </code>
  <button onclick={() => void choose()}>{t("settings.git.choose")}</button>
  <button disabled={!version?.customPath} onclick={() => void apply(null)}>
    {t("settings.git.reset")}
  </button>
</SettingsRow>

<h4>{t("settings.git.identity")}</h4>
<SettingsRow label={t("settings.git.globalName")}>
  <code>{identity?.global.name ?? none}</code>
</SettingsRow>
<SettingsRow label={t("settings.git.globalEmail")}>
  <code>{identity?.global.email ?? none}</code>
</SettingsRow>
{#if tab && identity?.local}
  <SettingsRow label={t("settings.git.repoName", { repo: tab.info.name })}>
    <code>{identity.local.name ?? none}</code>
  </SettingsRow>
  <SettingsRow label={t("settings.git.repoEmail", { repo: tab.info.name })}>
    <code>{identity.local.email ?? none}</code>
  </SettingsRow>
{/if}
<p class="hint">{t("settings.git.hint")}</p>

<h4>{t("settings.encoding.title")}</h4>
<SettingsRow label={t("settings.encoding.global")} hint={t("settings.encoding.global.hint")}>
  <select
    value={prefs.textEncoding}
    onchange={(e) => setTextEncoding(e.currentTarget.value as TextEncodingId)}
  >
    {#each TEXT_ENCODING_IDS as id (id)}
      <option value={id}>{t(`encoding.${id}`)}</option>
    {/each}
  </select>
</SettingsRow>
{#if tab}
  <SettingsRow
    label={t("settings.encoding.repo", { repo: tab.info.name })}
    hint={t("settings.encoding.repo.hint")}
  >
    <select
      value={repoEncoding(tab.id) ?? ""}
      onchange={(e) => {
        const value = e.currentTarget.value;
        setRepoEncoding(tab.id, isTextEncodingId(value) ? value : null);
      }}
    >
      <option value="">{t("settings.encoding.inherit")}</option>
      {#each TEXT_ENCODING_IDS as id (id)}
        <option value={id}>{t(`encoding.${id}`)}</option>
      {/each}
    </select>
  </SettingsRow>
{/if}
<p class="hint">{t("settings.encoding.hint")}</p>

<style>
  h4 {
    margin: 14px 0 2px;
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  h4:first-child {
    margin-top: 0;
  }
  code {
    max-width: 320px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  button {
    height: 26px;
    padding: 0 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .hint {
    margin: 12px 0 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .error {
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--diff-del-fg);
  }
</style>
