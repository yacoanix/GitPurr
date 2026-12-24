/**
 * `?net=hang` keeps fetch, pull and push pending until `cancel_operation` is called for them;
 * `?net=keychain` fails them as with a locked system keychain.
 */
export type NetScenario = "ok" | "hang" | "keychain";

const pending = new Map<string, () => void>();

/** Mocked fetch, pull or push: instant, or (in the `hang` scenario) pending until cancelled. */
export function mockNetworkOp(jobId: string | null, scenario: NetScenario): Promise<null> {
  if (scenario === "keychain") {
    return Promise.reject({
      kind: "secretStorage",
      message:
        "the system keychain is locked or not responding, so the stored sign-in could not be read",
    });
  }
  if (scenario !== "hang" || !jobId) return Promise.resolve(null);
  return new Promise((_, reject) => {
    pending.set(jobId, () =>
      reject({ kind: "cancelled", message: "The operation was cancelled." }),
    );
  });
}

/** Mocked `cancel_operation`: fails the pending call registered under `jobId`. */
export function mockCancelOperation(jobId: string): boolean {
  const fail = pending.get(jobId);
  if (!fail) return false;
  pending.delete(jobId);
  fail();
  return true;
}
