<script lang="ts">
  import { t } from "$lib/i18n";
</script>

<aside class="detail">
  <h2>{t("detail.title")}</h2>
  <p>{t("detail.empty")}</p>
</aside>

<style>
  .detail {
    width: 320px;
    flex-shrink: 0;
    padding: 14px;
    background: var(--surface-1);
    border-left: 1px solid var(--border);
  }
  h2 {
    margin: 0 0 6px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  p {
    margin: 0;
    font-size: 12px;
    color: var(--text-faint);
  }
</style>
