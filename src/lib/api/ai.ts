import { invoke } from "@tauri-apps/api/core";

export type AiProviderId =
  "claude" | "codex" | "gemini" | "copilot" | "cursor" | "ollama" | "lmstudio" | "custom";

export type AiProviderKind = "cli" | "local" | "custom";
export type AiProviderState = "available" | "notFound" | "notRunning";
export type AiLanguage = "auto" | "en" | "es";

export interface AiProviderStatus {
  id: AiProviderId;
  kind: AiProviderKind;
  state: AiProviderState;
  /** Headless mode of this tool could not be fully confirmed. */
  experimental: boolean;
  path: string | null;
  /** Models of a running local server. */
  models: string[];
}

export interface AiGenerateRequest {
  provider: AiProviderId;
  model: string | null;
  baseUrl: string | null;
  customCommand: string | null;
  /** Names the backend understands. */
  language: "auto" | "english" | "spanish";
}

export interface AiGeneratedMessage {
  summary: string;
  body: string;
  /** The diff was too large and was partly summarized for the model. */
  summarized: boolean;
}

export const aiDetectProviders = (ollamaUrl: string | null, lmstudioUrl: string | null) =>
  invoke<AiProviderStatus[]>("ai_detect_providers", { ollamaUrl, lmstudioUrl });

export const aiGenerateCommitMessage = (path: string, jobId: string, request: AiGenerateRequest) =>
  invoke<AiGeneratedMessage>("ai_generate_commit_message", { path, jobId, request });

export const aiCancel = (jobId: string) => invoke<boolean>("ai_cancel", { jobId });
