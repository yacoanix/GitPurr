import type { AiProviderStatus } from "#lib/api/ai.ts";

/** `?ai=none|some|error` picks what the AI commit message mock reports. */
export type AiScenario = "none" | "some" | "error";

const status = (
  id: AiProviderStatus["id"],
  kind: AiProviderStatus["kind"],
  state: AiProviderStatus["state"],
  extra: Partial<AiProviderStatus> = {},
): AiProviderStatus => ({
  id,
  kind,
  state,
  experimental: false,
  path: null,
  models: [],
  ...extra,
});

export function mockProviders(scenario: AiScenario): AiProviderStatus[] {
  if (scenario === "none") {
    return [
      status("claude", "cli", "notFound"),
      status("codex", "cli", "notFound"),
      status("gemini", "cli", "notFound", { experimental: true }),
      status("copilot", "cli", "notFound", { experimental: true }),
      status("cursor", "cli", "notFound", { experimental: true }),
      status("ollama", "local", "notFound"),
      status("lmstudio", "local", "notFound"),
      status("custom", "custom", "available"),
    ];
  }
  return [
    status("claude", "cli", "available", { path: "/usr/local/bin/claude" }),
    status("codex", "cli", "notFound"),
    status("gemini", "cli", "available", { experimental: true, path: "/usr/local/bin/gemini" }),
    status("copilot", "cli", "notFound", { experimental: true }),
    status("cursor", "cli", "notFound", { experimental: true }),
    status("ollama", "local", "available", { models: ["qwen3:8b", "llama3.2:3b"] }),
    status("lmstudio", "local", "notRunning"),
    status("custom", "custom", "available"),
  ];
}

const jobs = new Map<string, boolean>();

/** A generation that takes `delayMs`, can be cancelled, and may fail like a signed-out tool. */
export async function mockGenerate(
  jobId: string,
  scenario: AiScenario,
  delayMs: number,
): Promise<{ summary: string; body: string; summarized: boolean }> {
  jobs.set(jobId, false);
  const end = Date.now() + delayMs;
  while (Date.now() < end) {
    if (jobs.get(jobId)) {
      jobs.delete(jobId);
      throw { kind: "cancelled", message: "cancelled" };
    }
    await new Promise((r) => setTimeout(r, 50));
  }
  jobs.delete(jobId);
  if (scenario === "error") {
    throw { kind: "auth", message: "Not logged in. Please run /login" };
  }
  return {
    summary: "feat(staging): stage lines by clicking the diff gutter",
    body: "Clicking a gutter number selects that line and dragging selects a range.\n\nA partial stage no longer needs the line checkboxes.",
    summarized: false,
  };
}

export function mockCancel(jobId: string): boolean {
  if (!jobs.has(jobId)) return false;
  jobs.set(jobId, true);
  return true;
}
