import type { ChoiceConfig } from "#lib/components/common/choice.ts";
import type { PromptConfig, PromptResult } from "#lib/components/common/prompt.ts";
import type { WorktreeConfig, WorktreeResult } from "#lib/components/common/worktree.ts";

export interface ConfirmConfig {
  title: string;
  message: string;
  confirmLabel: string;
  danger?: boolean;
}

interface PromptRequest {
  config: PromptConfig;
  resolve: (result: PromptResult | null) => void;
}

interface ConfirmRequest {
  config: ConfirmConfig;
  resolve: (ok: boolean) => void;
}

interface ChoiceRequest {
  config: ChoiceConfig;
  resolve: (id: string | null) => void;
}

interface WorktreeRequest {
  config: WorktreeConfig;
  resolve: (result: WorktreeResult | null) => void;
}

interface DialogState {
  prompt: PromptRequest | null;
  confirm: ConfirmRequest | null;
  choice: ChoiceRequest | null;
  worktree: WorktreeRequest | null;
}

/** Dialogs requested by stores and actions; rendered by `DialogHost.svelte`. */
export const dialogs: DialogState = $state({
  prompt: null,
  confirm: null,
  choice: null,
  worktree: null,
});

/** Shows the "add worktree" dialog; resolves with the folder and branch or `null`. */
export function askWorktree(config: WorktreeConfig): Promise<WorktreeResult | null> {
  dialogs.worktree?.resolve(null);
  return new Promise((resolve) => {
    dialogs.worktree = { config, resolve };
  });
}

export function answerWorktree(result: WorktreeResult | null): void {
  const request = dialogs.worktree;
  dialogs.worktree = null;
  request?.resolve(result);
}

/** Shows an input dialog; resolves with the entered values or `null` when cancelled. */
export function askPrompt(config: PromptConfig): Promise<PromptResult | null> {
  dialogs.prompt?.resolve(null);
  return new Promise((resolve) => {
    dialogs.prompt = { config, resolve };
  });
}

export function answerPrompt(result: PromptResult | null): void {
  const request = dialogs.prompt;
  dialogs.prompt = null;
  request?.resolve(result);
}

/** Shows a confirmation dialog; resolves `true` when confirmed. */
export function askConfirm(config: ConfirmConfig): Promise<boolean> {
  dialogs.confirm?.resolve(false);
  return new Promise((resolve) => {
    dialogs.confirm = { config, resolve };
  });
}

export function answerConfirm(ok: boolean): void {
  const request = dialogs.confirm;
  dialogs.confirm = null;
  request?.resolve(ok);
}

/** Shows a dialog with several actions; resolves with the chosen id or `null` when cancelled. */
export function askChoice(config: ChoiceConfig): Promise<string | null> {
  dialogs.choice?.resolve(null);
  return new Promise((resolve) => {
    dialogs.choice = { config, resolve };
  });
}

export function answerChoice(id: string | null): void {
  const request = dialogs.choice;
  dialogs.choice = null;
  request?.resolve(id);
}
