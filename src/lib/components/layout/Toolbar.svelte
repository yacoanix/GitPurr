<script lang="ts">
  import { t, i18n, setLocale } from "$lib/i18n";
  import { theme, toggleTheme } from "$lib/themes/theme.svelte";
  import logo from "$lib/assets/logo.svg";
  import { activeTab } from "$lib/stores/repos.svelte";
  import { createBranchFromHead } from "$lib/stores/menuactions";
  import { getRepoOps } from "$lib/stores/ops.svelte";

  const tab = $derived(activeTab());
  const ops = $derived(tab ? getRepoOps(tab.id) : null);
  const busy = $derived(ops?.busy ?? false);

  function toggleLocale() {
    setLocale(i18n.locale === "en" ? "es" : "en");
  }
</script>

<header class="toolbar">
  <div class="brand">
    <img src={logo} alt="" width="28" height="28" />
    <span>{t("app.name")}</span>
  </div>
  <div class="actions">
    <button class="btn" disabled>{t("toolbar.fetch")}</button>
    <button class="btn" disabled>{t("toolbar.pull")}</button>
    <button class="btn" disabled>{t("toolbar.push")}</button>
    <button
      class="btn"
      disabled={!tab || (ops?.locked ?? true)}
      title={t("toolbar.branch.title")}
      onclick={() => tab && void createBranchFromHead(tab.id)}
    >
      {t("toolbar.branch")}
    </button>
    <button class="btn" disabled>{t("toolbar.stash")}</button>
    {#if busy}
      <span class="spinner" role="status" aria-label={t("ops.running")} title={t("ops.running")}
      ></span>
    {/if}
  </div>
  <div class="spacer"></div>
  <button class="btn" onclick={toggleTheme} title={t("toolbar.theme")}>
    {theme.current === "dark" ? t("theme.dark") : t("theme.light")}
  </button>
  <button class="btn" onclick={toggleLocale} title={t("toolbar.language")}>
    {i18n.locale.toUpperCase()}
  </button>
</header>

<style>
  .toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 48px;
    padding: 0 12px;
    background: var(--surface-1);
    border-bottom: 1px solid var(--border);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 700;
    letter-spacing: 0.02em;
    color: var(--accent);
    margin-right: 12px;
  }
  .actions {
    display: flex;
    gap: 6px;
  }
  .actions {
    align-items: center;
  }
  .spinner {
    width: 16px;
    height: 16px;
    margin-left: 4px;
    border: 2px solid var(--border-strong);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .spacer {
    flex: 1;
  }
  .btn {
    height: 30px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
    transition:
      background 0.15s ease,
      border-color 0.15s ease;
  }
  .btn:hover:not(:disabled) {
    background: var(--surface-3);
    border-color: var(--border-strong);
  }
  .btn:disabled {
    color: var(--text-faint);
    cursor: not-allowed;
    opacity: 0.7;
  }
</style>
