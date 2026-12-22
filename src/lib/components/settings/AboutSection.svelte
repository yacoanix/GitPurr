<script lang="ts">
  import { onMount } from "svelte";
  import logo from "#lib/assets/logo.svg";
  import { i18n, t } from "#lib/i18n/index.ts";
  import { appInfo, type AppInfo } from "#lib/api/app.ts";
  import { errorMessage } from "#lib/api/repo.ts";
  import { gitVersion, openExternal, type GitVersion } from "#lib/api/system.ts";
  import { diagnosticsReport, openLogFolder } from "#lib/api/diagnostics.ts";
  import { warn } from "#lib/stores/ops.svelte.ts";
  import { prefs } from "#lib/stores/prefs.svelte.ts";
  import { repos } from "#lib/stores/repos.svelte.ts";
  import { checkUpdates, updater } from "#lib/stores/updater.svelte.ts";

  const REPO_URL = "https://github.com/yacoanix/GitPurr";
  const SPONSOR_URL = "https://github.com/sponsors/yacoanix";
  const KOFI_URL = "https://ko-fi.com/gitpurr";

  let info = $state<AppInfo | null>(null);
  let git = $state<GitVersion | null>(null);

  onMount(async () => {
    try {
      git = await gitVersion();
    } catch {
      git = null;
    }
    try {
      info = await appInfo();
    } catch {
      info = null;
    }
  });

  let diagStatus = $state<string | null>(null);

  async function copyDiagnostics(): Promise<void> {
    try {
      const report = await diagnosticsReport(i18n.locale, prefs.theme, repos.tabs.length);
      await navigator.clipboard.writeText(report);
      diagStatus = t("settings.about.diagCopied");
    } catch (e) {
      diagStatus = t("settings.about.diagFailed", { message: errorMessage(e) });
    }
  }

  async function showLogFolder(): Promise<void> {
    try {
      await openLogFolder();
    } catch (e) {
      warn(errorMessage(e));
    }
  }

  async function openLink(url: string): Promise<void> {
    try {
      await openExternal(url);
    } catch (e) {
      warn(errorMessage(e));
    }
  }
</script>

<div class="about">
  <img src={logo} alt="" width="72" height="72" />
  <h3>{info?.name ?? t("app.name")}</h3>
  <p class="version">
    {info ? t("status.version", { version: info.version }) : t("status.loading")}
  </p>
  <div class="update">
    <button
      class="check"
      data-testid="check-updates"
      disabled={updater.phase !== "idle"}
      onclick={() => void checkUpdates(false)}
    >
      {updater.phase === "checking" ? t("update.checking") : t("update.check")}
    </button>
    {#if updater.error}
      <p class="meta">{t("update.failed", { message: updater.error })}</p>
    {:else if updater.result === "up-to-date"}
      <p class="meta">{t("update.upToDate")}</p>
    {:else if updater.result === "available" && updater.version}
      <p class="meta">{t("update.available", { version: updater.version })}</p>
    {/if}
  </div>
  {#if git}
    <p class="meta">{t("settings.about.git", { version: git.version })}</p>
  {/if}
  <p>{t("settings.about.tagline")}</p>
  <p class="meta">{t("settings.about.license")}</p>
  <button class="link" onclick={() => void openLink(REPO_URL)}>{REPO_URL}</button>
  <section class="sponsor" aria-labelledby="sponsor-title">
    <h4 id="sponsor-title">
      <svg class="heart" viewBox="0 0 16 16" aria-hidden="true">
        <path
          d="M8 14s-5.5-3.4-5.5-7.4A3.1 3.1 0 0 1 8 4.7a3.1 3.1 0 0 1 5.5 1.9C13.5 10.6 8 14 8 14z"
          fill="currentColor"
        />
      </svg>
      {t("settings.about.supportTitle")}
    </h4>
    <p class="meta">{t("settings.about.sponsorHint")}</p>
    <div class="sponsor-links">
      <button class="sponsor-btn sponsors" onclick={() => void openLink(SPONSOR_URL)}>
        <svg class="ico" viewBox="0 0 16 16" aria-hidden="true">
          <path
            d="M8 14s-5.5-3.4-5.5-7.4A3.1 3.1 0 0 1 8 4.7a3.1 3.1 0 0 1 5.5 1.9C13.5 10.6 8 14 8 14z"
            fill="currentColor"
          />
        </svg>
        {t("settings.about.sponsor")}
      </button>
      <button class="sponsor-btn kofi" onclick={() => void openLink(KOFI_URL)}>
        <svg class="ico" viewBox="0 0 16 16" aria-hidden="true">
          <path
            d="M2.5 6h8.5v3.2A3.8 3.8 0 0 1 7.2 13h-0.9a3.8 3.8 0 0 1-3.8-3.8z"
            fill="currentColor"
            stroke="currentColor"
            stroke-width="1.4"
            stroke-linejoin="round"
          />
          <path
            d="M11 7.2h1.2a1.7 1.7 0 0 1 0 3.4H10.6"
            fill="none"
            stroke="currentColor"
            stroke-width="1.4"
            stroke-linecap="round"
          />
          <path
            d="M5 1.8v2M7.6 1.8v2"
            stroke="currentColor"
            stroke-width="1.4"
            stroke-linecap="round"
          />
        </svg>
        {t("settings.about.kofi")}
      </button>
    </div>
  </section>
  <section class="diagnostics" aria-labelledby="diag-title">
    <h4 id="diag-title">{t("settings.about.diagTitle")}</h4>
    <p class="meta">{t("settings.about.diagHint")}</p>
    <div class="diag-actions">
      <button class="check" data-testid="copy-diagnostics" onclick={() => void copyDiagnostics()}>
        {t("settings.about.diagCopy")}
      </button>
      <button class="check" data-testid="open-log-folder" onclick={() => void showLogFolder()}>
        {t("settings.about.diagOpenLogs")}
      </button>
    </div>
    {#if diagStatus}<p class="meta" role="status">{diagStatus}</p>{/if}
  </section>
  <p class="meta credits">{t("settings.about.credits")}</p>
</div>

<style>
  .about {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: 100%;
    padding: 8px 0;
    box-sizing: border-box;
    text-align: center;
  }
  h3 {
    margin: 8px 0 0;
    font-size: calc(20px * var(--ui-scale, 1));
    color: var(--accent);
  }
  p {
    margin: 0;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .version,
  .meta {
    color: var(--text-muted);
  }
  .update {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    margin: 6px 0;
  }
  .check {
    padding: 4px 12px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .check:hover:not(:disabled) {
    background: var(--hover);
  }
  .check:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .sponsor {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    width: min(480px, 100%);
    margin-top: 16px;
    padding: 18px 20px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-1);
  }
  h4 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: calc(17px * var(--ui-scale, 1));
  }
  .sponsor-links {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 12px;
    margin-top: 4px;
  }
  .sponsor-btn {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: calc(42px * var(--ui-scale, 1));
    padding: 0 20px;
    border: none;
    border-radius: 8px;
    color: var(--brand-contrast);
    font: inherit;
    font-size: calc(15px * var(--ui-scale, 1));
    font-weight: 600;
    cursor: pointer;
    transition: filter 0.12s ease-out;
  }
  .sponsor-btn:hover {
    filter: brightness(1.12);
  }
  .sponsor-btn.sponsors {
    background: var(--brand-sponsors);
  }
  .sponsor-btn.kofi {
    background: var(--brand-kofi);
  }
  .diagnostics {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    width: min(480px, 100%);
    margin-top: 12px;
    padding: 14px 20px;
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .diagnostics h4 {
    font-size: calc(14px * var(--ui-scale, 1));
  }
  .diag-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
  }
  .heart {
    width: 18px;
    height: 18px;
    color: var(--brand-sponsors);
  }
  .ico {
    flex-shrink: 0;
    width: 18px;
    height: 18px;
  }
  .credits {
    max-width: 380px;
    margin-top: 12px;
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
</style>
