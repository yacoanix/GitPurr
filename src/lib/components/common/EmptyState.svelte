<script lang="ts">
  interface Props {
    kind: "commits" | "search";
    title: string;
    hint?: string;
  }
  let { kind, title, hint }: Props = $props();
</script>

<div class="empty" role="status">
  <svg viewBox="0 0 96 96" aria-hidden="true">
    {#if kind === "commits"}
      <path
        d="M30 12v72M30 48c0-14 36-8 36-30"
        fill="none"
        stroke="var(--border-strong)"
        stroke-width="3"
        stroke-linecap="round"
        stroke-dasharray="2 7"
      />
      <circle
        cx="30"
        cy="12"
        r="7"
        fill="var(--surface-3)"
        stroke="var(--accent)"
        stroke-width="2.5"
      />
      <circle
        cx="30"
        cy="84"
        r="7"
        fill="var(--surface-3)"
        stroke="var(--accent-2)"
        stroke-width="2.5"
      />
      <circle
        cx="66"
        cy="18"
        r="7"
        fill="var(--surface-3)"
        stroke="var(--lane-4)"
        stroke-width="2.5"
      />
      <path
        d="M72 62l6 6m0 0l6-6m-6 6V50"
        fill="none"
        stroke="var(--accent)"
        stroke-width="2.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    {:else}
      <circle
        cx="42"
        cy="42"
        r="22"
        fill="var(--surface-2)"
        stroke="var(--accent)"
        stroke-width="3"
      />
      <path d="M58 58l20 20" stroke="var(--accent)" stroke-width="5" stroke-linecap="round" />
      <path d="M33 42h18" stroke="var(--text-faint)" stroke-width="3" stroke-linecap="round" />
    {/if}
  </svg>
  <p class="title">{title}</p>
  {#if hint}<p class="hint">{hint}</p>{/if}
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 24px;
    text-align: center;
    animation: gp-fade-in 0.2s ease-out;
  }
  svg {
    width: 84px;
    height: 84px;
    margin-bottom: 6px;
    opacity: 0.9;
  }
  .title {
    margin: 0;
    font-size: calc(14px * var(--ui-scale, 1));
    color: var(--text);
  }
  .hint {
    margin: 0;
    max-width: 300px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
</style>
