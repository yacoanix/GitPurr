import type { MessageKey } from "#lib/i18n/index.ts";
import type { AiGenerateRequest, AiLanguage, AiProviderId, AiProviderStatus } from "#lib/api/ai.ts";

export const AI_PROVIDERS: readonly AiProviderId[] = [
  "claude",
  "codex",
  "gemini",
  "copilot",
  "cursor",
  "ollama",
  "lmstudio",
  "custom",
];
export const AI_LANGUAGES: readonly AiLanguage[] = ["auto", "en", "es"];
export const OLLAMA_DEFAULT_URL = "http://127.0.0.1:11434";
export const LMSTUDIO_DEFAULT_URL = "http://127.0.0.1:1234/v1";

/** Settings of one repository. */
export interface AiRepoPrefs {
  /** Turned off for this repository only; on wherever the master switch is on. */
  disabled: boolean;
  /** Provider used here instead of the global one. */
  provider: AiProviderId | null;
  /** Providers whose "your diff will be sent" notice was accepted for this repository. */
  confirmed: AiProviderId[];
}

export interface AiPrefs {
  /** Master switch; off until the user turns it on. */
  enabled: boolean;
  provider: AiProviderId | null;
  ollamaModel: string;
  lmstudioModel: string;
  /** Empty means the default address. */
  ollamaUrl: string;
  lmstudioUrl: string;
  customCommand: string;
  language: AiLanguage;
  repos: Record<string, AiRepoPrefs>;
}

export function defaultAiPrefs(): AiPrefs {
  return {
    enabled: false,
    provider: null,
    ollamaModel: "",
    lmstudioModel: "",
    ollamaUrl: "",
    lmstudioUrl: "",
    customCommand: "",
    language: "auto",
    repos: {},
  };
}

function isProvider(value: unknown): value is AiProviderId {
  return AI_PROVIDERS.includes(value as AiProviderId);
}

const str = (v: unknown): string => (typeof v === "string" ? v.trim() : "");

/** Parses stored AI preferences, ignoring anything invalid. */
export function parseAiPrefs(raw: unknown): AiPrefs {
  const prefs = defaultAiPrefs();
  if (!raw || typeof raw !== "object") return prefs;
  const s = raw as Record<string, unknown>;
  if (typeof s.enabled === "boolean") prefs.enabled = s.enabled;
  if (isProvider(s.provider)) prefs.provider = s.provider;
  prefs.ollamaModel = str(s.ollamaModel);
  prefs.lmstudioModel = str(s.lmstudioModel);
  prefs.ollamaUrl = str(s.ollamaUrl);
  prefs.lmstudioUrl = str(s.lmstudioUrl);
  prefs.customCommand = str(s.customCommand);
  if (AI_LANGUAGES.includes(s.language as AiLanguage)) prefs.language = s.language as AiLanguage;
  if (s.repos && typeof s.repos === "object") {
    for (const [path, value] of Object.entries(s.repos as Record<string, unknown>)) {
      if (!value || typeof value !== "object") continue;
      const r = value as Record<string, unknown>;
      prefs.repos[path] = {
        disabled: r.disabled === true,
        provider: isProvider(r.provider) ? r.provider : null,
        confirmed: Array.isArray(r.confirmed) ? r.confirmed.filter(isProvider) : [],
      };
    }
  }
  return prefs;
}

export function repoAi(prefs: AiPrefs, path: string): AiRepoPrefs {
  return prefs.repos[path] ?? { disabled: false, provider: null, confirmed: [] };
}

/** True for loopback addresses, where nothing leaves the machine. */
export function isLoopbackUrl(url: string): boolean {
  try {
    const host = new URL(url).hostname.toLowerCase();
    return host === "localhost" || host === "127.0.0.1" || host === "[::1]" || host === "::1";
  } catch {
    return false;
  }
}

export function baseUrlOf(prefs: AiPrefs, id: AiProviderId): string {
  if (id === "ollama") return prefs.ollamaUrl || OLLAMA_DEFAULT_URL;
  if (id === "lmstudio") return prefs.lmstudioUrl || LMSTUDIO_DEFAULT_URL;
  return "";
}

/** Providers that send the staged diff off this machine (every CLI, a custom command, or a
 * model server that is not on localhost). */
export function isCloudProvider(prefs: AiPrefs, id: AiProviderId): boolean {
  if (id === "ollama" || id === "lmstudio") return !isLoopbackUrl(baseUrlOf(prefs, id));
  return true;
}

/** The provider used in a repository: its override, else the global choice. */
export function effectiveProvider(prefs: AiPrefs, path: string): AiProviderId | null {
  return repoAi(prefs, path).provider ?? prefs.provider;
}

export type GenerateBlock = "off" | "noProvider" | "nothingStaged" | "busy";

/** Why the generate button cannot run right now; `null` when it can. */
export function generateBlock(
  prefs: AiPrefs,
  path: string,
  stagedCount: number,
  busy: boolean,
): GenerateBlock | null {
  if (!prefs.enabled || repoAi(prefs, path).disabled) return "off";
  if (!effectiveProvider(prefs, path)) return "noProvider";
  if (busy) return "busy";
  if (stagedCount === 0) return "nothingStaged";
  return null;
}

/** The notice about sending the diff has to be accepted once per repository and provider. */
export function needsCloudConfirmation(prefs: AiPrefs, path: string, id: AiProviderId): boolean {
  return isCloudProvider(prefs, id) && !repoAi(prefs, path).confirmed.includes(id);
}

/** Replacing text the user typed needs their agreement. */
export function hasDraftText(summary: string, body: string): boolean {
  return summary.trim() !== "" || body.trim() !== "";
}

export function modelOf(prefs: AiPrefs, id: AiProviderId): string | null {
  const m = id === "ollama" ? prefs.ollamaModel : id === "lmstudio" ? prefs.lmstudioModel : "";
  return m || null;
}

export function buildRequest(prefs: AiPrefs, id: AiProviderId): AiGenerateRequest {
  const language =
    prefs.language === "en" ? "english" : prefs.language === "es" ? "spanish" : "auto";
  return {
    provider: id,
    model: modelOf(prefs, id),
    baseUrl: id === "ollama" || id === "lmstudio" ? baseUrlOf(prefs, id) : null,
    customCommand: id === "custom" ? prefs.customCommand || null : null,
    language,
  };
}

/** Providers the user can pick: installed ones, plus the custom command once it is written. */
export function isSelectable(status: AiProviderStatus, prefs: AiPrefs): boolean {
  if (status.kind === "custom") return prefs.customCommand !== "";
  return status.state === "available";
}

/** The i18n key that explains a failed generation, and the technical detail to show with it. */
export function aiErrorInfo(error: unknown): { key: MessageKey; detail: string } {
  let kind = "";
  let message = "";
  if (typeof error === "string") message = error;
  else if (error && typeof error === "object") {
    const e = error as { kind?: unknown; message?: unknown };
    if (typeof e.kind === "string") kind = e.kind;
    if (typeof e.message === "string") message = e.message;
  }
  const known = [
    "auth",
    "timeout",
    "cancelled",
    "aiUnavailable",
    "aiEmpty",
    "aiBrokenTool",
  ] as const;
  const found = known.find((k) => k === kind);
  return { key: found ? `ai.error.${found}` : "ai.error.other", detail: message };
}

export function providerNameKey(id: AiProviderId): MessageKey {
  return `ai.provider.${id}` as const;
}
