import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { createHandlers, type Scenario } from "./handlers";

/** Unique string that must never appear in a production build (checked by the release review). */
export const MOCK_MARKER = "GITPURR_MOCK_LAYER_7f3a91";

/** Commands that write: they honour `?delay=` so busy states can be captured. */
const WRITES =
  /^(stage_|unstage_|discard_|apply_patch|commit|checkout|create_|delete_|rename_|merge|rebase|cherry_pick|revert|reset|stash_|push|pull|fetch)/;

function identityFrom(value: string | null): Scenario["identity"] {
  if (value === "1") return "mismatch";
  return value === "ambiguous" ? "ambiguous" : "none";
}

function scenarioFromUrl(search: string): Scenario {
  const q = new URLSearchParams(search);
  const git = q.get("git");
  const ai = q.get("ai");
  const net = q.get("net");
  return {
    name: q.get("mock") || "repo",
    git: git === "missing" || git === "old" ? git : "ok",
    update: q.get("update") === "1",
    dup: q.get("dup") === "1",
    lock: q.get("lock") === "1",
    ai: ai === "none" || ai === "error" ? ai : "some",
    aiDelay: Number(q.get("aidelay")) || 900,
    net: net === "hang" || net === "keychain" ? net : "ok",
    delay: Number(q.get("delay")) || 0,
    op: q.get("op") === "merge" ? "merge" : "none",
    enc: q.get("enc") === "1",
    untrackedOnly: q.get("wip") === "untracked",
    identity: identityFrom(q.get("identity")),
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
      if (handler) {
        const args = (payload ?? {}) as Record<string, unknown>;
        // `?delay=ms` makes writes slow so busy states can be captured.
        if (scenario.delay > 0 && WRITES.test(cmd)) {
          return new Promise((resolve, reject) =>
            setTimeout(() => {
              try {
                resolve(handler(args));
              } catch (e) {
                reject(e);
              }
            }, scenario.delay),
          );
        }
        return handler(args);
      }
      console.warn(`[mock] unmocked command: ${cmd}`, payload);
      return cmd.startsWith("list_") ? [] : null;
    },
    { shouldMockEvents: true },
  );
  console.info(`[mock] ${MOCK_MARKER} installed`, scenario);
}
