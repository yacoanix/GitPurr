<script lang="ts">
  import { t, type MessageKey } from "$lib/i18n";

  const sections: MessageKey[] = [
    "sidebar.local",
    "sidebar.remote",
    "sidebar.tags",
    "sidebar.stashes",
  ];
</script>

<aside class="sidebar">
  {#each sections as section (section)}
    <section>
      <h2>{t(section)}</h2>
      <p>{t("sidebar.empty")}</p>
    </section>
  {/each}
</aside>

<style>
  .sidebar {
    width: 240px;
    flex-shrink: 0;
    overflow-y: auto;
    padding: 8px 0;
    background: var(--surface-1);
    border-right: 1px solid var(--border);
  }
  section {
    padding: 8px 14px;
  }
  h2 {
    margin: 0 0 4px;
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
