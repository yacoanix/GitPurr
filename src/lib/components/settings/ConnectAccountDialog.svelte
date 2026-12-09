<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "$lib/i18n";
  import { accountTokenUrl, type Account, type ProviderId } from "$lib/api/integrations";
  import { errorMessage } from "$lib/api/repo";
  import { openExternal } from "$lib/api/system";
  import { connectAccount } from "$lib/stores/accounts.svelte";
  import {
    DEFAULT_HOSTS,
    PROVIDERS,
    REQUIRED_SCOPES,
    connectReady,
    hostEditable,
    integrationErrorKey,
    needsUsername,
  } from "$lib/stores/integrations";
  import { errorKind } from "$lib/components/common/clone";
  import AccountAvatar from "./AccountAvatar.svelte";
  import ProviderIcon from "./ProviderIcon.svelte";

  interface Props {
    provider?: ProviderId;
    onclose: () => void;
  }
  let { provider: initial = "github", onclose }: Props = $props();

  // The prop only seeds the form; later changes of it are intentionally ignored.
  // svelte-ignore state_referenced_locally
  let provider = $state<ProviderId>(initial);
  // svelte-ignore state_referenced_locally
  let host = $state(DEFAULT_HOSTS[initial]);
  let username = $state("");
  let token = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let connected = $state<Account | null>(null);
  let tokenInput = $state<HTMLInputElement>();

  const ready = $derived(connectReady({ provider, host, username, token }) && !busy);

  onMount(() => tokenInput?.focus());

  function pick(next: ProviderId): void {
    provider = next;
    host = DEFAULT_HOSTS[next];
    error = null;
  }

  function failure(e: unknown): string {
    const key = integrationErrorKey(errorKind(e));
    return key ? t(key) : errorMessage(e);
  }

  async function createToken(): Promise<void> {
    try {
      await openExternal(await accountTokenUrl(provider, host.trim() || null));
    } catch (e) {
      error = failure(e);
    }
  }

  async function submit(): Promise<void> {
    if (!ready) return;
    busy = true;
    error = null;
    try {
      connected = await connectAccount(
        provider,
        host.trim() || null,
        needsUsername(provider) ? username.trim() : null,
        token.trim(),
      );
      token = "";
    } catch (e) {
      error = failure(e);
    } finally {
      busy = false;
    }
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onclose();
    } else if (event.key === "Enter" && !(event.target instanceof HTMLButtonElement)) {
      event.preventDefault();
      if (connected) onclose();
      else void submit();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={() => !busy && onclose()}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="connect-title"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <h3 id="connect-title">{t("integrations.connect.title")}</h3>

    {#if connected}
      <div class="done" role="status">
        <AccountAvatar account={connected} size={40} />
        <div>
          <strong>{connected.displayName}</strong>
          <span class="muted">@{connected.username} · {connected.host}</span>
        </div>
      </div>
      <p class="ok">{t("integrations.connect.success")}</p>
      <div class="actions">
        <button class="btn primary" onclick={onclose}>{t("settings.close")}</button>
      </div>
    {:else}
      <div class="providers" role="radiogroup" aria-label={t("integrations.connect.provider")}>
        {#each PROVIDERS as id (id)}
          <button
            class="provider"
            class:active={provider === id}
            role="radio"
            aria-checked={provider === id}
            disabled={busy}
            onclick={() => pick(id)}
          >
            <ProviderIcon provider={id} size={20} />
            {t(`integrations.provider.${id}`)}
          </button>
        {/each}
      </div>

      {#if hostEditable(provider)}
        <label class="field">
          <span>{t("integrations.connect.host")}</span>
          <input
            bind:value={host}
            disabled={busy}
            spellcheck="false"
            autocomplete="off"
            placeholder={DEFAULT_HOSTS[provider]}
          />
        </label>
      {/if}

      {#if needsUsername(provider)}
        <label class="field">
          <span>{t("integrations.connect.email")}</span>
          <input
            bind:value={username}
            disabled={busy}
            spellcheck="false"
            autocomplete="off"
            placeholder="you@example.com"
          />
        </label>
      {/if}

      <label class="field">
        <span>{t("integrations.connect.token")}</span>
        <input
          bind:this={tokenInput}
          bind:value={token}
          type="password"
          disabled={busy}
          spellcheck="false"
          autocomplete="off"
        />
      </label>
      <p class="note">
        {t("integrations.connect.scopes", { scopes: REQUIRED_SCOPES[provider] })}
      </p>
      <button class="link" type="button" disabled={busy} onclick={() => void createToken()}>
        {t("integrations.connect.createToken")}
      </button>
      <p class="note">{t("integrations.connect.keychain")}</p>

      {#if error}<p class="failure" role="alert">{error}</p>{/if}

      <div class="actions">
        <button class="btn" disabled={busy} onclick={onclose}>{t("dialog.cancel")}</button>
        <button class="btn primary" disabled={!ready} onclick={() => void submit()}>
          {busy ? t("integrations.connect.validating") : t("integrations.connect.confirm")}
        </button>
      </div>
    {/if}
  </div>
</div>

<style>
  .backdrop {
    animation: gp-fade-in 0.12s ease-out;
    position: fixed;
    inset: 0;
    z-index: 210;
    display: grid;
    place-items: center;
    background: rgba(5, 3, 15, 0.55);
  }
  .dialog {
    animation: gp-dialog-in 0.12s ease-out;
    width: min(480px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    overflow-y: auto;
    padding: 18px 20px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
  }
  h3 {
    margin: 0 0 12px;
    font-size: calc(15px * var(--ui-scale, 1));
  }
  .providers {
    display: flex;
    gap: 6px;
    margin-bottom: 10px;
  }
  .provider {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 7px 8px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .provider:hover:not(:disabled) {
    background: var(--hover);
  }
  .provider.active {
    border-color: var(--accent);
    background: var(--surface-3);
  }
  .field {
    display: block;
    margin-bottom: 8px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .field > span {
    display: block;
    margin-bottom: 4px;
  }
  input {
    width: 100%;
    padding: 6px 9px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  input:focus {
    outline: none;
    border-color: var(--accent);
  }
  input:disabled {
    opacity: 0.6;
  }
  .note {
    margin: 4px 0;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-faint);
    overflow-wrap: anywhere;
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    text-decoration: underline;
    cursor: pointer;
  }
  .failure {
    margin: 10px 0 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--status-deleted);
    overflow-wrap: anywhere;
  }
  .done {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-1);
  }
  .done div {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .muted {
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .ok {
    margin: 10px 0 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 14px;
  }
  .btn {
    padding: 6px 14px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .btn:hover:not(:disabled) {
    background: var(--hover);
  }
  .btn.primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-contrast);
    font-weight: 600;
  }
  .btn.primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
