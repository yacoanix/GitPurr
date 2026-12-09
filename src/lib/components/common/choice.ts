/** One button of a choice dialog. */
export interface Choice {
  id: string;
  label: string;
  /** Rendered in the destructive color. */
  danger?: boolean;
  /** Rendered as the main action. */
  primary?: boolean;
}

/** A dialog with several actions plus Cancel (see `ChoiceDialog.svelte`). */
export interface ChoiceConfig {
  title: string;
  message: string;
  choices: Choice[];
}
