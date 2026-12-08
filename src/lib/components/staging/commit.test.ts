import { describe, expect, it } from "vitest";
import {
  SUMMARY_WARN_LENGTH,
  canCommit,
  composeMessage,
  summaryLength,
  summaryState,
} from "./commit";

describe("summaryState", () => {
  it("warns above 72 characters", () => {
    expect(summaryState("a".repeat(SUMMARY_WARN_LENGTH))).toBe("ok");
    expect(summaryState("a".repeat(SUMMARY_WARN_LENGTH + 1))).toBe("warn");
  });
  it("counts code points, not UTF-16 units", () => {
    expect(summaryLength("😀😀")).toBe(2);
  });
});

describe("composeMessage", () => {
  it("separates summary and body with a blank line", () => {
    expect(composeMessage(" fix ", "")).toBe("fix");
    expect(composeMessage("fix", "\nwhy\n")).toBe("fix\n\nwhy");
  });
});

describe("canCommit", () => {
  const base = { summary: "msg", stagedCount: 1, amend: false, busy: false };
  it("needs a summary and staged files", () => {
    expect(canCommit(base)).toBe(true);
    expect(canCommit({ ...base, summary: "  " })).toBe(false);
    expect(canCommit({ ...base, stagedCount: 0 })).toBe(false);
  });
  it("allows a message-only amend", () => {
    expect(canCommit({ ...base, stagedCount: 0, amend: true })).toBe(true);
    expect(canCommit({ ...base, stagedCount: 0, amend: true, summary: "" })).toBe(false);
  });
  it("is disabled while busy", () => {
    expect(canCommit({ ...base, busy: true })).toBe(false);
  });
});
