<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import { errorMessage } from "#lib/api/repo.ts";
  import { open } from "@tauri-apps/plugin-dialog";
  import {
    gitIdentity,
    gitVersion,
    clearRepoIdentity,
    setGitPath,
    setRepoIdentity,
    type GitIdentity,
    type GitVersion,
  } from "#lib/api/system.ts";
  import { firstRun, recheckGit, saveIdentity } from "#lib/stores/firstrun.svelte.ts";
  import { identityChanged, identityValid } from "#lib/stores/firstrun.ts";
  import { TEXT_ENCODING_IDS, isTextEncodingId, type TextEncodingId } from "#lib/api/encoding.ts";
  import { accounts, loadAccounts } from "#lib/stores/accounts.svelte.ts";
  import { getRepoIdentity, refreshIdentityEverywhere } from "#lib/stores/identity.svelte.ts";
  import { repoEncoding } from "#lib/stores/encoding.svelte.ts";
  import { prefs } from "#lib/stores/prefs.svelte.ts";
  import { activeTab } from "#lib/stores/repos.svelte.ts";
  import { setRepoEncoding, setTextEncoding } from "#lib/stores/settings.svelte.ts";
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

  let globalName = $state("");
  let globalEmail = $state("");
  let repoName = $state("");
  let repoEmail = $state("");
  let globalMsg = $state<{ ok: boolean; text: string } | null>(null);
  let repoMsg = $state<{ ok: boolean; text: string } | null>(null);

  const globalCurrent = $derived(identity?.global ?? { name: null, email: null });
  const localCurrent = $derived(identity?.local ?? { name: null, email: null });
  const globalCanSave = $derived(
    identityValid(globalName, globalEmail) &&
      identityChanged(globalName, globalEmail, globalCurrent),
  );
  const repoCanSave = $derived(
    identityValid(repoName, repoEmail) && identityChanged(repoName, repoEmail, localCurrent),
  );
  const repoIdentity = $derived(tab ? getRepoIdentity(tab.id) : null);
  const candidates = $derived(repoIdentity?.status?.candidates ?? []);
  const accountsWithIdentity = $derived(accounts.list.filter((a) => a.commitIdentity));
  const hasLocal = $derived(!!(localCurrent.name || localCurrent.email));

  /** Reloads the identity and refills the form fields from it. */
  async function loadIdentity(): Promise<void> {
    try {
      identity = await gitIdentity(tab?.id ?? null);
    } catch {
      identity = null;
    }
    void refreshIdentityEverywhere();
    void repoIdentity?.refresh();
    globalName = identity?.global.name ?? "";
    globalEmail = identity?.global.email ?? "";
    repoName = identity?.local?.name ?? "";
    repoEmail = identity?.local?.email ?? "";
  }

  async function saveGlobal(): Promise<void> {
    globalMsg = null;
    if (await saveIdentity(globalName, globalEmail)) {
      globalMsg = { ok: true, text: t("settings.git.identity.saved") };
    } else {
      globalMsg = { ok: false, text: firstRun.error ?? "" };
    }
    await loadIdentity();
  }

  async function saveRepo(): Promise<void> {
    if (!tab) return;
    repoMsg = null;
    try {
      await setRepoIdentity(tab.id, repoName.trim(), repoEmail.trim());
      repoMsg = { ok: true, text: t("settings.git.identity.saved") };
    } catch (e) {
      repoMsg = { ok: false, text: errorMessage(e) };
    }
    await loadIdentity();
  }

  async function useGlobal(): Promise<void> {
    if (!tab) return;
    repoMsg = null;
    try {
      await clearRepoIdentity(tab.id);
      repoMsg = { ok: true, text: t("settings.git.identity.saved") };
    } catch (e) {
      repoMsg = { ok: false, text: errorMessage(e) };
    }
    await loadIdentity();
  }

  async function bindAccount(id: string): Promise<void> {
    repoMsg = null;
    if (await repoIdentity?.bind(id || null)) {
      repoMsg = { ok: true, text: t("settings.git.identity.saved") };
    } else if (repoIdentity?.error) {
      repoMsg = { ok: false, text: repoIdentity.error };
    }
  }

  /** Fills the repository fields with an account's identity; the user still saves. */
  function fromAccount(id: string): void {
    const picked = accounts.list.find((a) => a.id === id)?.commitIdentity;
    if (!picked) return;
    repoName = picked.name;
    repoEmail = picked.email;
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
    await loadIdentity();
    if (!accounts.loaded) void loadAccounts().catch(() => undefined);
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
  <input
    type="text"
    bind:value={globalName}
    placeholder={t("settings.git.identity.namePh")}
    spellcheck="false"
  />
</SettingsRow>
<SettingsRow label={t("settings.git.globalEmail")}>
  <input
    type="text"
    bind:value={globalEmail}
    placeholder={t("settings.git.identity.emailPh")}
    spellcheck="false"
  />
</SettingsRow>
<div class="actions">
  {#if globalMsg}
    <span class={globalMsg.ok ? "ok" : "error"}>{globalMsg.text}</span>
  {/if}
  <button disabled={!globalCanSave} onclick={() => void saveGlobal()}>
    {t("settings.git.identity.save")}
  </button>
</div>
<p class="hint">{t("settings.git.hint")}</p>
{#if tab}
  {#if candidates.length > 0}
    <SettingsRow label={t("settings.git.repoAccount")} hint={t("settings.git.repoAccount.hint")}>
      <select
        value={repoIdentity?.status?.bound ?? ""}
        disabled={repoIdentity?.busy}
        onchange={(e) => void bindAccount(e.currentTarget.value)}
      >
        <option value="">{t("settings.git.repoAccount.auto")}</option>
        {#each candidates as c (c.accountId)}
          <option value={c.accountId}>{c.label}</option>
        {/each}
      </select>
    </SettingsRow>
  {/if}
  {#if repoIdentity?.ignored}
    <p class="hint ignored" data-testid="identity-ignored">
      {t("settings.git.identityHidden")}
      <button onclick={() => repoIdentity?.unignore()}>
        {t("settings.git.identityHidden.show")}
      </button>
    </p>
  {/if}
  {#if accountsWithIdentity.length > 0}
    <SettingsRow label={t("settings.git.fromAccount")}>
      <select value="" onchange={(e) => fromAccount(e.currentTarget.value)}>
        <option value="">{t("settings.git.fromAccount.pick")}</option>
        {#each accountsWithIdentity as a (a.id)}
          <option value={a.id}>
            {a.commitIdentity?.name} &lt;{a.commitIdentity?.email}&gt; — @{a.username}
          </option>
        {/each}
      </select>
    </SettingsRow>
  {/if}
  <SettingsRow label={t("settings.git.repoName", { repo: tab.info.name })}>
    <input
      type="text"
      bind:value={repoName}
      placeholder={identity?.global.name ?? none}
      spellcheck="false"
    />
  </SettingsRow>
  <SettingsRow label={t("settings.git.repoEmail", { repo: tab.info.name })}>
    <input
      type="text"
      bind:value={repoEmail}
      placeholder={identity?.global.email ?? none}
      spellcheck="false"
    />
  </SettingsRow>
  <div class="actions">
    {#if repoMsg}
      <span class={repoMsg.ok ? "ok" : "error"}>{repoMsg.text}</span>
    {/if}
    <button disabled={!hasLocal} onclick={() => void useGlobal()}>
      {t("settings.git.identity.useGlobal")}
    </button>
    <button disabled={!repoCanSave} onclick={() => void saveRepo()}>
      {t("settings.git.identity.save")}
    </button>
  </div>
  <p class="hint">{t("settings.git.identity.repoHint", { repo: tab.info.name })}</p>
{/if}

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
  input[type="text"] {
    box-sizing: border-box;
    width: calc(240px * var(--ui-scale, 1));
    height: calc(26px * var(--ui-scale, 1));
    padding: 0 8px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  input[type="text"]:focus {
    outline: none;
    border-color: var(--accent);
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
  .actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    padding: 8px 0 0;
  }
  .ok {
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .error {
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--diff-del-fg);
  }
</style>
