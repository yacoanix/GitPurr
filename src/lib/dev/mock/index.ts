import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { createHandlers, type Scenario } from "./handlers";

/** Unique string that must never appear in a production build (checked by the release review). */
export const MOCK_MARKER = "GITPURR_MOCK_LAYER_7f3a91";

function scenarioFromUrl(search: string): Scenario {
  const q = new URLSearchParams(search);
  const git = q.get("git");
  const ai = q.get("ai");
  return {
    name: q.get("mock") || "repo",
    git: git === "missing" || git === "old" ? git : "ok",
    update: q.get("update") === "1",
    lock: q.get("lock") === "1",
    ai: ai === "none" || ai === "error" ? ai : "some",
    aiDelay: Number(q.get("aidelay")) || 900,
  };
}

/**
 * Replaces the Tauri IPC with fixtures so the UI runs in a plain browser. Only reachable when
 * the app is built with `VITE_GITPURR_MOCK=1` (see `src/routes/+layout.ts`).
 */
export function installMock(): void {
  const scenario = scenarioFromUrl(globalThis.location?.search ?? "");
  const handlers = createHandlers({ scenario, lockActive: scenario.lock });
  mockWindows("main");
  mockIPC(
    (cmd, payload) => {
      const handler = handlers[cmd];
      if (handler) return handler((payload ?? {}) as Record<string, unknown>);
      console.warn(`[mock] unmocked command: ${cmd}`, payload);
      return cmd.startsWith("list_") ? [] : null;
    },
    { shouldMockEvents: true },
  );
  console.info(`[mock] ${MOCK_MARKER} installed`, scenario);
}
