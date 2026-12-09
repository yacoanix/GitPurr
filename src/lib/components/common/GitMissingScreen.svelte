<script lang="ts">
  import { t } from "$lib/i18n";
  import logo from "$lib/assets/logo.svg";
  import { openExternal } from "$lib/api/system";
  import { recheckGit } from "$lib/stores/firstrun.svelte";
  import { INSTALL_HINTS, detectOs } from "$lib/stores/firstrun";

  const os = detectOs(globalThis.navigator);
  const hint = INSTALL_HINTS[os];
  let checking = $state(false);

  async function recheck(): Promise<void> {
    checking = true;
    await recheckGit();
    checking = false;
  }
</script>

<div class="screen" role="alertdialog" aria-modal="true" aria-labelledby="nogit-title">
  <div class="card">
    <img src={logo} alt="" width="64" height="64" />
    <h1 id="nogit-title">{t("nogit.title")}</h1>
    <p>{t("nogit.body")}</p>
    <h2>{t(`nogit.install.${os}`)}</h2>
    <code>{hint.text}</code>
    {#if hint.link}
      <button class="link" onclick={() => hint.link && void openExternal(hint.link)}>
        {hint.link}
      </button>
    {/if}
    <p class="note">{t("nogit.restart")}</p>
    <button class="primary" disabled={checking} onclick={() => void recheck()}>
      {checking ? t("status.loading") : t("nogit.recheck")}
    </button>
  </div>
</div>

<style>
  .screen {
    position: fixed;
    inset: 0;
    z-index: 300;
    display: grid;
    place-items: center;
    padding: 24px;
    background: var(--bg);
  }
  .card {
    display: flex;
    flex-direction: column;
    align-items: center;
    max-width: 460px;
    text-align: center;
  }
  h1 {
    margin: 12px 0 6px;
    font-size: calc(20px * var(--ui-scale, 1));
  }
  h2 {
    margin: 16px 0 6px;
    font-size: calc(11px * var(--ui-scale, 1));
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  p {
    margin: 0;
    color: var(--text-muted);
  }
  code {
    padding: 6px 12px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-1);
    color: var(--text);
    user-select: all;
  }
  .link {
    margin-top: 8px;
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font: inherit;
    cursor: pointer;
    text-decoration: underline;
  }
  .note {
    margin-top: 14px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .primary {
    margin-top: 14px;
    height: 36px;
    padding: 0 22px;
    border: none;
    border-radius: 8px;
    background: var(--accent);
    color: var(--accent-contrast);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  .primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .primary:disabled {
    opacity: 0.6;
  }
</style>
