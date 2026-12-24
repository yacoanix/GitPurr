import { beforeEach, describe, expect, it } from "vitest";
import { setLocale } from "#lib/i18n/index.ts";
import { dialogForError, errorHintKey } from "./neterrors";

const ctx = { branch: "feature", upstream: "origin/feature" };

beforeEach(() => setLocale("en"));

describe("dialogForError", () => {
  it("offers to set the upstream when the branch tracks nothing", () => {
    const dialog = dialogForError("noUpstream", ctx);
    expect(dialog?.message).toContain("origin/feature");
    expect(dialog?.choices.map((c) => c.id)).toEqual(["setUpstream"]);
  });

  it("offers pull or a dangerous force push after a rejection", () => {
    const dialog = dialogForError("pushRejected", ctx);
    expect(dialog?.choices.map((c) => c.id)).toEqual(["pull", "force"]);
    expect(dialog?.choices.find((c) => c.id === "force")?.danger).toBe(true);
    expect(dialog?.choices.find((c) => c.id === "pull")?.danger).toBeUndefined();
  });

  it("offers merge or rebase when pull needs a strategy", () => {
    const dialog = dialogForError("pullNeedsStrategy", ctx);
    expect(dialog?.choices.map((c) => c.id)).toEqual(["merge", "rebase"]);
  });

  it("has no dialog for other kinds", () => {
    expect(dialogForError("auth", ctx)).toBeNull();
    expect(dialogForError("git", ctx)).toBeNull();
  });
});

describe("errorHintKey", () => {
  it("explains credential problems and timeouts", () => {
    expect(errorHintKey("auth")).toBe("ops.error.auth");
    expect(errorHintKey("timeout")).toBe("ops.error.timeout");
    expect(errorHintKey("dirtyWorktree")).toBe("ops.error.dirty");
    expect(errorHintKey("oauthReauth")).toBe("ops.error.reauth");
    expect(errorHintKey("secretStorage")).toBe("ops.error.keychain");
    expect(errorHintKey("git")).toBeNull();
  });
});
