import { logFrontendError } from "#lib/api/diagnostics.ts";

/** Longest message forwarded to the backend log. */
const MAX_LENGTH = 2000;
/** The same message is forwarded at most this many times per session. */
const MAX_REPEATS = 3;

/** Text of whatever was thrown, with the stack when there is one. */
export function describeError(value: unknown): string {
  let text: string;
  if (value instanceof Error) text = value.stack ?? `${value.name}: ${value.message}`;
  else if (typeof value === "string") text = value;
  else {
    try {
      text = JSON.stringify(value) ?? String(value);
    } catch {
      text = String(value);
    }
  }
  return text.length > MAX_LENGTH ? `${text.slice(0, MAX_LENGTH)}... [truncated]` : text;
}

/** Forwards a message unless it was already sent too often (the backend also rate-limits). */
export function createForwarder(
  send: (source: string, message: string) => Promise<unknown>,
): (source: string, value: unknown) => void {
  const counts = new Map<string, number>();
  return (source, value) => {
    const message = describeError(value);
    const seen = counts.get(message) ?? 0;
    if (seen >= MAX_REPEATS) return;
    if (counts.size > 200) counts.clear();
    counts.set(message, seen + 1);
    send(source, message).catch(() => {
      // Not inside Tauri or the backend is gone: nothing else to do.
    });
  };
}

/** Sends `window.onerror` and unhandled rejections to the backend log; returns the cleanup. */
export function installErrorForwarding(target: Window = window): () => void {
  const forward = createForwarder(logFrontendError);
  const onError = (event: ErrorEvent) => {
    const where = event.filename ? ` (${event.filename}:${event.lineno}:${event.colno})` : "";
    forward("error", event.error ?? `${event.message}${where}`);
  };
  const onRejection = (event: PromiseRejectionEvent) => forward("unhandledrejection", event.reason);
  target.addEventListener("error", onError);
  target.addEventListener("unhandledrejection", onRejection);
  return () => {
    target.removeEventListener("error", onError);
    target.removeEventListener("unhandledrejection", onRejection);
  };
}
