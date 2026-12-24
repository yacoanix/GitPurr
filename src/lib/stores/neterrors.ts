import type { Choice, ChoiceConfig } from "#lib/components/common/choice.ts";
import { t, type MessageKey } from "#lib/i18n/index.ts";

export interface NetErrorContext {
  /** Branch being pushed or pulled. */
  branch: string;
  /** Remote branch it would track (`origin/main`). */
  upstream: string;
}

/**
 * Dialog offered for an error kind of push / pull that the user can act on;
 * `null` for kinds that are shown in the error panel instead.
 */
export function dialogForError(kind: string, ctx: NetErrorContext): ChoiceConfig | null {
  switch (kind) {
    case "noUpstream":
      return {
        title: t("net.noUpstream.title"),
        message: t("net.noUpstream.message", { branch: ctx.branch, upstream: ctx.upstream }),
        choices: [{ id: "setUpstream", label: t("net.noUpstream.confirm"), primary: true }],
      };
    case "pushRejected": {
      const choices: Choice[] = [
        { id: "pull", label: t("net.rejected.pull"), primary: true },
        { id: "force", label: t("net.rejected.force"), danger: true },
      ];
      return {
        title: t("net.rejected.title"),
        message: t("net.rejected.message", { branch: ctx.branch }),
        choices,
      };
    }
    case "pullNeedsStrategy":
      return {
        title: t("net.strategy.title"),
        message: t("net.strategy.message", { branch: ctx.branch }),
        choices: [
          { id: "merge", label: t("net.strategy.merge"), primary: true },
          { id: "rebase", label: t("net.strategy.rebase") },
        ],
      };
    default:
      return null;
  }
}

/** Explanatory text shown above the git output of a failed operation. */
export function errorHintKey(kind: string): MessageKey | null {
  switch (kind) {
    case "dirtyWorktree":
      return "ops.error.dirty";
    case "auth":
      return "ops.error.auth";
    case "oauthReauth":
      return "ops.error.reauth";
    case "timeout":
      return "ops.error.timeout";
    case "secretStorage":
      return "ops.error.keychain";
    case "nothingToStash":
      return "ops.error.nothingToStash";
    default:
      return null;
  }
}
