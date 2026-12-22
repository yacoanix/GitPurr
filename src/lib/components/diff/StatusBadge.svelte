<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import type { FileStatus } from "#lib/api/diff.ts";

  let { status }: { status: FileStatus } = $props();

  const LETTERS: Record<FileStatus, string> = {
    added: "A",
    modified: "M",
    deleted: "D",
    renamed: "R",
    copied: "C",
    typechange: "T",
  };
</script>

<span class="badge {status}" title={t(`status.${status}`)}>{LETTERS[status]}</span>

<style>
  .badge {
    flex-shrink: 0;
    display: inline-grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border-radius: 4px;
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 700;
    color: var(--bg);
  }
  .added {
    background: var(--status-added);
  }
  .modified {
    background: var(--status-modified);
  }
  .deleted {
    background: var(--status-deleted);
  }
  .renamed,
  .copied {
    background: var(--status-renamed);
  }
  .typechange {
    background: var(--accent-2);
  }
</style>
