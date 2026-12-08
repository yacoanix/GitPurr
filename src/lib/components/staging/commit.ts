/** Summary length above which the counter turns into a warning. */
export const SUMMARY_WARN_LENGTH = 72;

export type SummaryState = "ok" | "warn";

export function summaryState(summary: string): SummaryState {
  return Array.from(summary).length > SUMMARY_WARN_LENGTH ? "warn" : "ok";
}

export function summaryLength(summary: string): number {
  return Array.from(summary).length;
}

/** Joins summary and description into a commit message. */
export function composeMessage(summary: string, body: string): string {
  const s = summary.trim();
  const b = body.trim();
  return b ? `${s}\n\n${b}` : s;
}

export interface CommitInputs {
  summary: string;
  stagedCount: number;
  amend: boolean;
  busy: boolean;
}

/** A commit needs a summary and either staged files or an amend (message-only amend is allowed). */
export function canCommit({ summary, stagedCount, amend, busy }: CommitInputs): boolean {
  if (busy || summary.trim() === "") return false;
  return amend || stagedCount > 0;
}
