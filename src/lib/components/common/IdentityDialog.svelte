<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import { firstRun, saveIdentity, skipIdentity } from "#lib/stores/firstrun.svelte.ts";
  import { identityValid } from "#lib/stores/firstrun.ts";

  let name = $state(firstRun.check?.identity.name ?? "");
  let email = $state(firstRun.check?.identity.email ?? "");
  let busy = $state(false);
  let nameInput = $state<HTMLInputElement>();

  const ready = $derived(identityValid(name, email) && !busy);

  onMount(() => nameInput?.focus());

  async function submit(): Promise<void> {
    if (!ready) return;
    busy = true;
    await saveIdentity(name, email);
    busy = false;
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      skipIdentity();
    } else if (event.key === "Enter" && !(event.target instanceof HTMLButtonElement)) {
      event.preventDefault();
      void submit();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="backdrop">
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="identity-title"
    tabindex="-1"
  >
    <h3 id="identity-title">{t("identity.title")}</h3>
    <p class="intro">{t("identity.intro")}</p>
    <label class="field">
      <span>{t("identity.name")}</span>
      <input bind:this={nameInput} bind:value={name} autocomplete="name" spellcheck="false" />
    </label>
    <label class="field">
      <span>{t("identity.email")}</span>
      <input bind:value={email} type="email" autocomplete="email" spellcheck="false" />
    </label>
    {#if firstRun.error}<p class="failure" role="alert">{firstRun.error}</p>{/if}
    <div class="actions">
      <button class="btn" onclick={skipIdentity}>{t("identity.skip")}</button>
      <button class="btn primary" disabled={!ready} onclick={() => void submit()}>
        {t("identity.save")}
      </button>
    </div>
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
    width: min(440px, calc(100vw - 32px));
    padding: 18px 20px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
  }
  h3 {
    margin: 0 0 6px;
    font-size: calc(15px * var(--ui-scale, 1));
  }
  .intro {
    margin: 0 0 12px;
    font-size: calc(13px * var(--ui-scale, 1));
    color: var(--text-muted);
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
  .failure {
    margin: 4px 0 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--status-deleted);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 12px;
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
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
