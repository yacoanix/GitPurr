<script lang="ts">
  import { t } from "$lib/i18n";
</script>

<main class="main">
  <div class="empty">
    <div class="icon" aria-hidden="true"></div>
    <h1>{t("main.empty.title")}</h1>
    <p>{t("main.empty.hint")}</p>
  </div>
</main>

<style>
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--bg);
  }
  .empty {
    text-align: center;
    max-width: 360px;
  }
  .icon {
    width: 56px;
    height: 56px;
    margin: 0 auto 16px;
    border-radius: 16px;
    background: linear-gradient(135deg, var(--lane-0), var(--lane-4) 55%, var(--lane-1));
    opacity: 0.85;
  }
  h1 {
    margin: 0 0 6px;
    font-size: 20px;
    font-weight: 600;
  }
  p {
    margin: 0;
    color: var(--text-muted);
    font-size: 14px;
  }
</style>
