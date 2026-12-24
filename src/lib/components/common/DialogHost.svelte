<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import ChoiceDialog from "./ChoiceDialog.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import ContextMenuHost from "./ContextMenuHost.svelte";
  import DragGhost from "./DragGhost.svelte";
  import ErrorPanel from "./ErrorPanel.svelte";
  import PromptDialog from "./PromptDialog.svelte";
  import Toast from "./Toast.svelte";
  import ShortcutsDialog from "./ShortcutsDialog.svelte";
  import CommandPalette from "#lib/components/palette/CommandPalette.svelte";
  import { paletteUi } from "#lib/stores/palette.svelte.ts";
  import RebaseEditor from "#lib/components/rebase/RebaseEditor.svelte";
  import { rebaseUi } from "#lib/stores/rebase.svelte.ts";
  import SettingsDialog from "#lib/components/layout/SettingsDialog.svelte";
  import { settingsUi } from "#lib/stores/settings.svelte.ts";
  import WorktreeDialog from "./WorktreeDialog.svelte";
  import CloneDialog from "./CloneDialog.svelte";
  import CleanupDialog from "./CleanupDialog.svelte";
  import { cleanupUi } from "#lib/stores/cleanup.svelte.ts";
  import NewRepoDialog from "./NewRepoDialog.svelte";
  import NewRemoteRepoDialog from "#lib/components/remotes/NewRemoteRepoDialog.svelte";
  import IdentityDialog from "./IdentityDialog.svelte";
  import GitMissingScreen from "./GitMissingScreen.svelte";
  import PullRequestDialog from "./PullRequestDialog.svelte";
  import CreatePullRequestDialog from "./CreatePullRequestDialog.svelte";
  import { closeCreatePr, closePrDetail, prUi } from "#lib/stores/prdialogs.svelte.ts";
  import { repoDialogs } from "#lib/stores/repodialogs.svelte.ts";
  import { firstRun } from "#lib/stores/firstrun.svelte.ts";
  import {
    answerChoice,
    answerConfirm,
    answerPrompt,
    answerWorktree,
    dialogs,
  } from "#lib/stores/dialogs.svelte.ts";
  import { dismissNotice, dismissOpError, dismissWarning, opsUi } from "#lib/stores/ops.svelte.ts";
</script>

{#if settingsUi.open}
  <SettingsDialog />
{/if}

{#if settingsUi.shortcuts}
  <ShortcutsDialog />
{/if}

{#if paletteUi.open}
  <CommandPalette />
{/if}

{#if rebaseUi.editor && rebaseUi.path}
  <RebaseEditor path={rebaseUi.path} editor={rebaseUi.editor} />
{/if}

{#if cleanupUi.path}
  {#key cleanupUi.path}
    <CleanupDialog path={cleanupUi.path} />
  {/key}
{/if}

{#if repoDialogs.clone}
  <CloneDialog />
{/if}

{#if repoDialogs.newRepo}
  <NewRepoDialog />
{/if}

{#if repoDialogs.remoteRepo}
  {#key repoDialogs.remoteRepo}
    <NewRemoteRepoDialog request={repoDialogs.remoteRepo} />
  {/key}
{/if}

{#if firstRun.identityOpen && !firstRun.blocking}
  <IdentityDialog />
{/if}

{#if firstRun.blocking}
  <GitMissingScreen />
{/if}

<ContextMenuHost />
<DragGhost />

{#if prUi.detail}
  {#key prUi.detail}
    <PullRequestDialog path={prUi.detail.path} pr={prUi.detail.pr} onclose={closePrDetail} />
  {/key}
{/if}

{#if prUi.create}
  {#key prUi.create}
    <CreatePullRequestDialog
      path={prUi.create.path}
      source={prUi.create.source}
      onclose={closeCreatePr}
    />
  {/key}
{/if}

{#if dialogs.prompt}
  {#key dialogs.prompt}
    <PromptDialog
      config={dialogs.prompt.config}
      onsubmit={(result) => answerPrompt(result)}
      oncancel={() => answerPrompt(null)}
    />
  {/key}
{/if}

{#if dialogs.worktree}
  {#key dialogs.worktree}
    <WorktreeDialog
      config={dialogs.worktree.config}
      onsubmit={(result) => answerWorktree(result)}
      oncancel={() => answerWorktree(null)}
    />
  {/key}
{/if}

{#if dialogs.choice}
  {#key dialogs.choice}
    <ChoiceDialog config={dialogs.choice.config} onchoose={(id) => answerChoice(id)} />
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
    action={opsUi.error.action}
    ondismiss={dismissOpError}
  />
{/if}

<Toast message={opsUi.warning} ondismiss={dismissWarning} timeout={9000} tone="error" />
<Toast
  message={opsUi.notice}
  ondismiss={dismissNotice}
  timeout={opsUi.noticeAction ? 9000 : 4000}
  tone="info"
  action={opsUi.noticeAction}
/>
