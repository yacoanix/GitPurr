<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import type { NetProgress } from "#lib/stores/progress.svelte.ts";

  interface Props {
    progress: NetProgress | null;
  }
  let { progress }: Props = $props();

  const indeterminate = $derived(
    progress !== null && (progress.refreshing || progress.phase === null),
  );
  const label = $derived(
    progress?.refreshing
      ? t("progress.refreshing")
      : progress?.phase
        ? t(`progress.${progress.phase}`)
        : t("progress.working"),
  );
</script>

{#if progress}
  <div
    class="bar"
    role="progressbar"
    aria-label={label}
    title={label}
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={indeterminate ? undefined : progress.percent}
  >
    <div
      class="fill"
      class:indeterminate
      style:width={indeterminate ? undefined : `${progress.percent}%`}
    ></div>
  </div>
{/if}

<style>
  .bar {
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 3px;
    overflow: hidden;
    background: transparent;
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.15s ease;
  }
  .fill.indeterminate {
    width: 30%;
    animation: slide 1.1s ease-in-out infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(340%);
    }
  }
</style>
