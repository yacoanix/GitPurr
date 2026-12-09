<script lang="ts">
  import { onMount } from "svelte";
  import logo from "$lib/assets/logo.svg";
  import { t } from "$lib/i18n";
  import { appInfo, type AppInfo } from "$lib/api/app";
  import { errorMessage } from "$lib/api/repo";
  import { openExternal } from "$lib/api/system";
  import { warn } from "$lib/stores/ops.svelte";

  const REPO_URL = "https://github.com/yacoanix/GitPurr";

  let info = $state<AppInfo | null>(null);

  onMount(async () => {
    try {
      info = await appInfo();
    } catch {
      info = null;
    }
  });

  async function openRepo(): Promise<void> {
    try {
      await openExternal(REPO_URL);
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
  <p>{t("settings.about.tagline")}</p>
  <p class="meta">{t("settings.about.license")}</p>
  <button class="link" onclick={openRepo}>{REPO_URL}</button>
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
