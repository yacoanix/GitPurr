<script lang="ts">
  import { t } from "#lib/i18n/index.ts";

  interface Props {
    /** Diameter in px. */
    size?: number;
    /** Accessible name; defaults to the generic "Working…". */
    label?: string;
  }
  let { size = 12, label }: Props = $props();
</script>

<span
  class="spinner"
  role="status"
  aria-label={label ?? t("ops.running")}
  style:width="{size}px"
  style:height="{size}px"
></span>

<style>
  .spinner {
    display: inline-block;
    flex-shrink: 0;
    box-sizing: border-box;
    border: 2px solid var(--border-strong);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
    vertical-align: middle;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation-duration: 2.4s;
    }
  }
</style>
