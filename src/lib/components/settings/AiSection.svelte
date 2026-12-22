<script lang="ts">
  import { onMount } from "svelte";
  import { t, type MessageKey } from "#lib/i18n/index.ts";
  import type { AiLanguage, AiProviderId, AiProviderStatus } from "#lib/api/ai.ts";
  import {
    AI_LANGUAGES,
    LMSTUDIO_DEFAULT_URL,
    OLLAMA_DEFAULT_URL,
    isCloudProvider,
    isSelectable,
    providerNameKey,
    repoAi,
  } from "#lib/stores/ai.ts";
  import {
    aiDetection,
    detectAiProviders,
    setAiBaseUrl,
    setAiCustomCommand,
    setAiEnabled,
    setAiLanguage,
    setAiModel,
    setAiProvider,
    updateRepoAi,
  } from "#lib/stores/ai.svelte.ts";
  import { prefs } from "#lib/stores/prefs.svelte.ts";
  import { activeTab } from "#lib/stores/repos.svelte.ts";
  import SettingsRow from "./SettingsRow.svelte";

  const tab = $derived(activeTab());
  const repo = $derived(tab ? repoAi(prefs.ai, tab.id) : null);
  const usable = $derived(aiDetection.providers.filter((p) => isSelectable(p, prefs.ai)));

  function statusKey(p: AiProviderStatus): MessageKey {
    if (p.kind === "custom") return "ai.status.custom";
    if (p.state === "available") {
      return p.kind === "local" ? "ai.status.running" : "ai.status.installed";
    }
    return p.state === "notRunning" ? "ai.status.notRunning" : "ai.status.notFound";
  }

  function modelsOf(id: "ollama" | "lmstudio"): string[] {
    return aiDetection.providers.find((p) => p.id === id)?.models ?? [];
  }

  onMount(() => {
    void detectAiProviders();
  });
</script>

<p class="hint first">{t("ai.settings.intro")}</p>

<SettingsRow label={t("ai.settings.enable")} hint={t("ai.settings.enable.hint")}>
  <input
    type="checkbox"
    checked={prefs.ai.enabled}
    onchange={(e) => setAiEnabled(e.currentTarget.checked)}
  />
</SettingsRow>

{#if prefs.ai.enabled}
  <h4>{t("ai.settings.repository")}</h4>
  {#if tab && repo}
    <SettingsRow
      label={t("ai.settings.repoEnable", { repo: tab.info.name })}
      hint={t("ai.settings.repoEnable.hint")}
    >
      <input
        type="checkbox"
        checked={!repo.disabled}
        onchange={(e) => updateRepoAi(tab.id, { disabled: !e.currentTarget.checked })}
      />
    </SettingsRow>
    <SettingsRow label={t("ai.settings.repoProvider")} hint={t("ai.settings.repoProvider.hint")}>
      <select
        value={repo.provider ?? ""}
        onchange={(e) =>
          updateRepoAi(tab.id, {
            provider: (e.currentTarget.value || null) as AiProviderId | null,
          })}
      >
        <option value="">{t("ai.settings.useGlobal")}</option>
        {#each usable as p (p.id)}
          <option value={p.id}>{t(providerNameKey(p.id))}</option>
        {/each}
      </select>
    </SettingsRow>
  {:else}
    <p class="hint">{t("ai.settings.noRepo")}</p>
  {/if}

  <h4>
    {t("ai.settings.provider")}
    <button class="small" disabled={aiDetection.loading} onclick={() => void detectAiProviders()}>
      {aiDetection.loading ? t("ai.settings.detecting") : t("ai.settings.redetect")}
    </button>
  </h4>
  {#if aiDetection.error}<p class="error">{aiDetection.error}</p>{/if}
  <div class="providers" role="radiogroup" aria-label={t("ai.settings.provider")}>
    {#each aiDetection.providers as p (p.id)}
      {@const selectable = isSelectable(p, prefs.ai)}
      <label class="provider" class:off={!selectable}>
        <input
          type="radio"
          name="ai-provider"
          value={p.id}
          checked={prefs.ai.provider === p.id}
          disabled={!selectable}
          onchange={() => setAiProvider(p.id)}
        />
        <span class="name">{t(providerNameKey(p.id))}</span>
        {#if p.experimental}<span class="badge" title={t("ai.experimental.hint")}>
            {t("ai.experimental")}
          </span>{/if}
        <span class="badge scope">
          {isCloudProvider(prefs.ai, p.id) ? t("ai.scope.cloud") : t("ai.scope.local")}
        </span>
        <span class="state" class:ok={p.state === "available" && selectable}>
          {t(statusKey(p))}
        </span>
      </label>
    {/each}
  </div>
  <p class="hint">{t("ai.settings.cloudNote")}</p>

  <h4>{t("ai.settings.localServers")}</h4>
  {#each ["ollama", "lmstudio"] as const as id (id)}
    <SettingsRow label={t("ai.settings.model", { provider: t(providerNameKey(id)) })}>
      <select
        value={id === "ollama" ? prefs.ai.ollamaModel : prefs.ai.lmstudioModel}
        onchange={(e) => setAiModel(id, e.currentTarget.value)}
      >
        <option value="">{t("ai.settings.modelAuto")}</option>
        {#each modelsOf(id) as m (m)}
          <option value={m}>{m}</option>
        {/each}
      </select>
    </SettingsRow>
    <SettingsRow label={t("ai.settings.url", { provider: t(providerNameKey(id)) })}>
      <input
        type="text"
        class="text"
        placeholder={id === "ollama" ? OLLAMA_DEFAULT_URL : LMSTUDIO_DEFAULT_URL}
        value={id === "ollama" ? prefs.ai.ollamaUrl : prefs.ai.lmstudioUrl}
        onchange={(e) => {
          setAiBaseUrl(id, e.currentTarget.value);
          void detectAiProviders();
        }}
      />
    </SettingsRow>
  {/each}

  <h4>{t("ai.settings.custom")}</h4>
  <SettingsRow label={t("ai.settings.customCommand")} hint={t("ai.settings.customCommand.hint")}>
    <input
      type="text"
      class="text wide"
      placeholder="my-llm --stdin"
      spellcheck="false"
      value={prefs.ai.customCommand}
      onchange={(e) => setAiCustomCommand(e.currentTarget.value)}
    />
  </SettingsRow>

  <h4>{t("ai.settings.output")}</h4>
  <SettingsRow label={t("ai.settings.language")} hint={t("ai.settings.language.hint")}>
    <select
      value={prefs.ai.language}
      onchange={(e) => setAiLanguage(e.currentTarget.value as AiLanguage)}
    >
      {#each AI_LANGUAGES as option (option)}
        <option value={option}>{t(`ai.language.${option}`)}</option>
      {/each}
    </select>
  </SettingsRow>
{/if}

<style>
  h4 {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 18px 0 2px;
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .hint {
    margin: 10px 0 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .hint.first {
    margin: 0 0 8px;
  }
  .error {
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--diff-del-fg);
  }
  .small {
    height: 24px;
    padding: 0 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    letter-spacing: normal;
    text-transform: none;
    cursor: pointer;
  }
  .small:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .providers {
    display: flex;
    flex-direction: column;
  }
  .provider {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 0;
    border-bottom: 1px solid var(--border);
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .provider.off {
    cursor: default;
    color: var(--text-faint);
  }
  .provider input {
    accent-color: var(--accent);
  }
  .name {
    min-width: 0;
  }
  .badge {
    padding: 1px 6px;
    border: 1px solid var(--status-modified);
    border-radius: 10px;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--status-modified);
  }
  .badge.scope {
    border-color: var(--border-strong);
    color: var(--text-muted);
  }
  .state {
    margin-left: auto;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .state.ok {
    color: var(--status-added);
  }
  .text {
    width: 240px;
    padding: 5px 8px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-1);
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .text.wide {
    width: 320px;
  }
</style>
