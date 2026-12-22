<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import {
    accountTokenUrl,
    oauthAvailable,
    oauthCancel,
    oauthStart,
    type Account,
    type DeviceCodeInfo,
    type ProviderId,
  } from "#lib/api/integrations.ts";
  import { errorMessage } from "#lib/api/repo.ts";
  import { openExternal } from "#lib/api/system.ts";
  import { connectAccount, finishOAuth } from "#lib/stores/accounts.svelte.ts";
  import {
    DEFAULT_HOSTS,
    PROVIDERS,
    REQUIRED_SCOPES,
    connectReady,
    formatCountdown,
    hostEditable,
    integrationErrorKey,
    signInHostOffered,
    needsUsername,
    secondsLeft,
  } from "#lib/stores/integrations.ts";
  import { errorKind } from "#lib/components/common/clone.ts";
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

  // OAuth device flow (github.com only).
  let oauthOk = $state(false);
  let useToken = $state(false);
  let starting = $state(false);
  let flow = $state<DeviceCodeInfo | null>(null);
  let left = $state(0);
  let copied = $state(false);
  let timer: ReturnType<typeof setInterval> | undefined;

  const ready = $derived(connectReady({ provider, host, username, token }) && !busy);
  const signInOffered = $derived(signInHostOffered(provider, host));
  const showTokenForm = $derived(!signInOffered || useToken);
  const providerName = $derived(t(`integrations.provider.${provider}`));
  const locked = $derived(busy || starting);
  const frozen = $derived(locked || flow !== null);

  onMount(() => tokenInput?.focus());
  onDestroy(stopTimer);

  $effect(() => {
    const p = provider;
    const h = host;
    if (!signInHostOffered(p, h)) {
      oauthOk = false;
      return;
    }
    let live = true;
    oauthAvailable(p, h.trim() || null)
      .then((v) => {
        if (live) oauthOk = v;
      })
      .catch(() => {
        if (live) oauthOk = false;
      });
    return () => {
      live = false;
    };
  });

  function pick(next: ProviderId): void {
    provider = next;
    host = DEFAULT_HOSTS[next];
    error = null;
    useToken = false;
  }

  function stopTimer(): void {
    if (timer !== undefined) clearInterval(timer);
    timer = undefined;
  }

  async function copyCode(code: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(code);
      copied = true;
    } catch {
      // Clipboard unavailable: the code is still visible.
    }
  }

  async function openProviderPage(url: string): Promise<void> {
    try {
      await openExternal(url);
    } catch (e) {
      error = failure(e);
    }
  }

  async function signIn(): Promise<void> {
    if (starting || flow) return;
    error = null;
    starting = true;
    let info: DeviceCodeInfo;
    try {
      info = await oauthStart(provider, host.trim() || null);
    } catch (e) {
      error = failure(e);
      return;
    } finally {
      starting = false;
    }
    flow = info;
    copied = false;
    left = info.expiresIn;
    const deadline = Date.now() + info.expiresIn * 1000;
    timer = setInterval(() => (left = secondsLeft(deadline, Date.now())), 1000);
    if (info.flow === "device") void copyCode(info.userCode);
    void openProviderPage(info.verificationUri);
    try {
      connected = await finishOAuth(info.sessionId);
    } catch (e) {
      // A cancellation already reset the view.
      if (flow?.sessionId === info.sessionId) error = failure(e);
    } finally {
      if (flow?.sessionId === info.sessionId) {
        flow = null;
        stopTimer();
      }
    }
  }

  function cancelFlow(): void {
    const current = flow;
    flow = null;
    stopTimer();
    if (current) void oauthCancel(current.sessionId).catch(() => undefined);
  }

  function close(): void {
    cancelFlow();
    onclose();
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
      close();
    } else if (event.key === "Enter" && !(event.target instanceof HTMLButtonElement)) {
      event.preventDefault();
      if (connected) close();
      else if (flow || starting || !showTokenForm) return;
      else void submit();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={() => !locked && close()}>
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
        <button class="btn primary" onclick={close}>{t("settings.close")}</button>
      </div>
    {:else}
      <div class="providers" role="radiogroup" aria-label={t("integrations.connect.provider")}>
        {#each PROVIDERS as id (id)}
          <button
            class="provider"
            class:active={provider === id}
            role="radio"
            aria-checked={provider === id}
            disabled={frozen}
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
            disabled={frozen}
            spellcheck="false"
            autocomplete="off"
            placeholder={DEFAULT_HOSTS[provider]}
          />
        </label>
      {/if}

      {#if needsUsername(provider) && showTokenForm && !flow}
        <label class="field">
          <span>{t("integrations.connect.email")}</span>
          <input
            bind:value={username}
            disabled={frozen}
            spellcheck="false"
            autocomplete="off"
            placeholder="you@example.com"
          />
        </label>
      {/if}

      {#if flow && flow.flow === "authCode"}
        <p class="note">
          {t("integrations.oauth.browserInstructions", { provider: providerName })}
        </p>
        <div class="actions start">
          <button
            class="btn primary"
            onclick={() => flow && void openProviderPage(flow.verificationUri)}
          >
            {t("integrations.oauth.openAgain")}
          </button>
        </div>
        <p class="waiting" role="status">
          <span class="spinner" aria-hidden="true"></span>
          {t("integrations.oauth.waitingBrowser")}
          <span class="muted">
            {t("integrations.oauth.timeoutIn", { time: formatCountdown(left) })}
          </span>
        </p>
        <p class="note">{t("integrations.oauth.browserPort")}</p>
      {:else if flow}
        <p class="note">{t("integrations.oauth.instructions", { provider: providerName })}</p>
        <div class="code-row">
          <span class="code" aria-live="polite">{flow.userCode}</span>
          <button class="btn" onclick={() => flow && void copyCode(flow.userCode)}>
            {copied ? t("integrations.oauth.copied") : t("integrations.oauth.copy")}
          </button>
        </div>
        <div class="actions start">
          <button
            class="btn primary"
            onclick={() => flow && void openProviderPage(flow.verificationUri)}
          >
            {t("integrations.oauth.open", { provider: providerName })}
          </button>
        </div>
        <p class="waiting" role="status">
          <span class="spinner" aria-hidden="true"></span>
          {t("integrations.oauth.waiting")}
          <span class="muted">
            {t("integrations.oauth.expiresIn", { time: formatCountdown(left) })}
          </span>
        </p>
      {:else if signInOffered && !useToken}
        <button
          class="btn primary wide signin"
          disabled={!oauthOk || starting}
          title={oauthOk ? undefined : t("integrations.oauth.unavailable")}
          onclick={() => void signIn()}
        >
          <ProviderIcon {provider} size={16} />
          {starting
            ? t("integrations.oauth.starting", { provider: providerName })
            : error
              ? t("integrations.oauth.retry")
              : t("integrations.oauth.signIn", { provider: providerName })}
        </button>
        <button
          class="link"
          type="button"
          disabled={starting}
          onclick={() => {
            useToken = true;
            error = null;
          }}
        >
          {t("integrations.oauth.useToken")}
        </button>
      {/if}

      {#if showTokenForm && !flow}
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
        {#if signInOffered}
          <button
            class="link"
            type="button"
            disabled={busy}
            onclick={() => {
              useToken = false;
              error = null;
            }}
          >
            {t("integrations.oauth.useSignIn", { provider: providerName })}
          </button>
        {/if}
      {/if}

      {#if error}<p class="failure" role="alert">{error}</p>{/if}

      <div class="actions">
        <button class="btn" disabled={locked} onclick={flow ? cancelFlow : close}>
          {t("dialog.cancel")}
        </button>
        {#if showTokenForm && !flow}
          <button class="btn primary" disabled={!ready} onclick={() => void submit()}>
            {busy ? t("integrations.connect.validating") : t("integrations.connect.confirm")}
          </button>
        {/if}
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
  .signin {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
  }
  .signin :global(.icon) {
    color: inherit;
  }
  .btn.wide {
    display: block;
    width: 100%;
    margin-bottom: 8px;
  }
  .code-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin: 8px 0;
    padding: 12px 14px;
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    background: var(--surface-1);
  }
  .code {
    font-family: var(--font-mono, monospace);
    font-size: calc(26px * var(--ui-scale, 1));
    font-weight: 700;
    letter-spacing: 0.12em;
    user-select: all;
  }
  .actions.start {
    justify-content: flex-start;
    margin-top: 8px;
  }
  .waiting {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    margin: 14px 0 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .spinner {
    width: 12px;
    height: 12px;
    border: 2px solid var(--border-strong);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: connect-spin 0.8s linear infinite;
  }
  @keyframes connect-spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
