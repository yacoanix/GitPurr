<script lang="ts">
  import { t } from "$lib/i18n";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import ContextMenuHost from "./ContextMenuHost.svelte";
  import DragGhost from "./DragGhost.svelte";
  import ErrorPanel from "./ErrorPanel.svelte";
  import PromptDialog from "./PromptDialog.svelte";
  import Toast from "./Toast.svelte";
  import { answerConfirm, answerPrompt, dialogs } from "$lib/stores/dialogs.svelte";
  import { dismissNotice, dismissOpError, opsUi } from "$lib/stores/ops.svelte";
</script>

<ContextMenuHost />
<DragGhost />

{#if dialogs.prompt}
  {#key dialogs.prompt}
    <PromptDialog
      config={dialogs.prompt.config}
      onsubmit={(result) => answerPrompt(result)}
      oncancel={() => answerPrompt(null)}
    />
  {/key}
{/if}

<ConfirmDialog
  open={dialogs.confirm !== null}
  title={dialogs.confirm?.config.title ?? ""}
  message={dialogs.confirm?.config.message ?? ""}
  confirmLabel={dialogs.confirm?.config.confirmLabel ?? t("dialog.cancel")}
  danger={dialogs.confirm?.config.danger ?? false}
  onconfirm={() => answerConfirm(true)}
  oncancel={() => answerConfirm(false)}
/>

{#if opsUi.error}
  <ErrorPanel
    title={opsUi.error.title}
    message={opsUi.error.message}
    kind={opsUi.error.kind}
    ondismiss={dismissOpError}
  />
{/if}

<Toast message={opsUi.notice} ondismiss={dismissNotice} timeout={4000} tone="info" />
