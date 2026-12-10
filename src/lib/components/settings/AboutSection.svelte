<script lang="ts">
  import { onMount } from "svelte";
  import logo from "$lib/assets/logo.svg";
  import { t } from "$lib/i18n";
  import { appInfo, type AppInfo } from "$lib/api/app";
  import { errorMessage } from "$lib/api/repo";
  import { gitVersion, openExternal, type GitVersion } from "$lib/api/system";
  import { warn } from "$lib/stores/ops.svelte";
  import { checkUpdates, updater } from "$lib/stores/updater.svelte";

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
  <div class="sponsor">
    <p class="meta">{t("settings.about.sponsorHint")}</p>
    <div class="sponsor-links">
      <button class="check" onclick={() => void openLink(SPONSOR_URL)}>
        <span class="heart" aria-hidden="true">&#9829;</span>
        {t("settings.about.sponsor")}
      </button>
      <button class="check" onclick={() => void openLink(KOFI_URL)}>
        <span aria-hidden="true">&#9749;</span>
        {t("settings.about.kofi")}
      </button>
    </div>
  </div>
  <p class="meta credits">{t("settings.about.credits")}</p>
</div>

<style>
  .about {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding-top: 16px;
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
    gap: 6px;
    max-width: 380px;
    margin-top: 10px;
  }
  .sponsor-links {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
  }
  .heart {
    color: var(--status-deleted);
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
