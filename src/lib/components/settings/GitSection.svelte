<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "$lib/i18n";
  import { errorMessage } from "$lib/api/repo";
  import { gitIdentity, gitVersion, type GitIdentity, type GitVersion } from "$lib/api/system";
  import { activeTab } from "$lib/stores/repos.svelte";
  import SettingsRow from "./SettingsRow.svelte";

  let version = $state<GitVersion | null>(null);
  let identity = $state<GitIdentity | null>(null);
  let error = $state<string | null>(null);
  const tab = $derived(activeTab());
  const none = $derived(t("settings.git.notSet"));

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
{:else}
  <SettingsRow label={t("settings.git.path")}>
    <code title={version?.path}>{version?.path ?? t("status.loading")}</code>
  </SettingsRow>
  <SettingsRow label={t("settings.git.version")}>
    <code>{version?.version ?? t("status.loading")}</code>
  </SettingsRow>
{/if}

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
