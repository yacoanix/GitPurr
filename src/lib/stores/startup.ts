export const SPLASH_MIN_MS = 400;
export const SPLASH_TIMEOUT_MS = 8000;
export const SPLASH_FADE_MS = 200;

const sleep = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * Resolves once every startup task has settled (failures are ignored), but never before
 * `minMs` (avoids a flash) and never after `timeoutMs` (a hung call must not trap the user).
 */
export async function awaitStartup(
  tasks: Promise<unknown>[],
  minMs = SPLASH_MIN_MS,
  timeoutMs = SPLASH_TIMEOUT_MS,
): Promise<void> {
  await Promise.all([
    Promise.race([Promise.allSettled(tasks), sleep(timeoutMs)]),
    sleep(Math.min(minMs, timeoutMs)),
  ]);
}
