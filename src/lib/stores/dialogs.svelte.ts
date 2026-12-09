import type { PromptConfig, PromptResult } from "$lib/components/common/prompt";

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

interface DialogState {
  prompt: PromptRequest | null;
  confirm: ConfirmRequest | null;
}

/** Dialogs requested by stores and actions; rendered by `DialogHost.svelte`. */
export const dialogs: DialogState = $state({ prompt: null, confirm: null });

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
