<script lang="ts">
  import Spinner from "./Spinner.svelte";

  /** Translated message, e.g. "Loading diff…". */
  let { text }: { text: string } = $props();
</script>

<span class="loading" aria-busy="true">
  <Spinner label={text} />
  <span>{text}</span>
</span>

<style>
  .loading {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
</style>
