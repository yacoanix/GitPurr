import type { MessageKey } from "#lib/i18n/index.ts";
import {
  aiCancel,
  aiDetectProviders,
  aiGenerateCommitMessage,
  type AiGeneratedMessage,
  type AiLanguage,
  type AiProviderId,
  type AiProviderStatus,
} from "#lib/api/ai.ts";
import {
  aiErrorInfo,
  buildRequest,
  effectiveProvider,
  generateBlock,
  hasDraftText,
  needsCloudConfirmation,
  repoAi,
  type AiRepoPrefs,
  type GenerateBlock,
} from "#lib/stores/ai.ts";
import { getRepoCommit } from "#lib/stores/commit.svelte.ts";
import { prefs, savePrefs } from "#lib/stores/prefs.svelte.ts";
import { getOrCreate } from "#lib/stores/registry.svelte.ts";
import { getRepoStatus } from "#lib/stores/status.svelte.ts";

// --- Settings -------------------------------------------------------------------------------

export function setAiEnabled(value: boolean): void {
  prefs.ai.enabled = value;
  savePrefs();
}

export function setAiProvider(id: AiProviderId | null): void {
  prefs.ai.provider = id;
  // Picking a tool means the user wants to use it: turn the feature on.
  if (id) prefs.ai.enabled = true;
  savePrefs();
}

export function setAiLanguage(language: AiLanguage): void {
  prefs.ai.language = language;
  savePrefs();
}

export function setAiCustomCommand(command: string): void {
  prefs.ai.customCommand = command.trim();
  savePrefs();
}

export function setAiModel(id: "ollama" | "lmstudio", model: string): void {
  if (id === "ollama") prefs.ai.ollamaModel = model;
  else prefs.ai.lmstudioModel = model;
  savePrefs();
}

export function setAiBaseUrl(id: "ollama" | "lmstudio", url: string): void {
  if (id === "ollama") prefs.ai.ollamaUrl = url.trim();
  else prefs.ai.lmstudioUrl = url.trim();
  savePrefs();
}

/** Changes the AI settings of one repository. */
export function updateRepoAi(path: string, patch: Partial<AiRepoPrefs>): void {
  prefs.ai.repos[path] = { ...repoAi(prefs.ai, path), ...patch };
  savePrefs();
}

// --- Detection ------------------------------------------------------------------------------

interface Detection {
  providers: AiProviderStatus[];
  loading: boolean;
  error: string | null;
  loaded: boolean;
}

export const aiDetection: Detection = $state({
  providers: [],
  loading: false,
  error: null,
  loaded: false,
});

/** Looks for installed AI tools and running local model servers. */
export async function detectAiProviders(): Promise<void> {
  if (aiDetection.loading) return;
  aiDetection.loading = true;
  aiDetection.error = null;
  try {
    aiDetection.providers = await aiDetectProviders(
      prefs.ai.ollamaUrl || null,
      prefs.ai.lmstudioUrl || null,
    );
    aiDetection.loaded = true;
  } catch (e) {
    aiDetection.error = aiErrorInfo(e).detail;
  } finally {
    aiDetection.loading = false;
  }
}

// --- Generation -----------------------------------------------------------------------------

let jobCounter = 0;

/** AI commit message generation of one repository. */
export class RepoAi {
  readonly path: string;
  generating = $state(false);
  /** Failure of the last run: i18n key and technical detail. */
  error = $state.raw<{ key: MessageKey; detail: string } | null>(null);
  /** The last result came from a diff that was partly summarized. */
  summarized = $state(false);
  /** A cloud provider waits for the user to accept that the diff leaves the machine. */
  confirmingCloud = $state<AiProviderId | null>(null);
  /** A result waits for the user to agree to replace what is typed. */
  pendingReplace = $state.raw<AiGeneratedMessage | null>(null);

  private jobId: string | null = null;

  constructor(path: string) {
    this.path = path;
  }

  get provider(): AiProviderId | null {
    return effectiveProvider(prefs.ai, this.path);
  }

  block(): GenerateBlock | null {
    const staged = getRepoStatus(this.path).staged.length;
    return generateBlock(prefs.ai, this.path, staged, this.generating);
  }

  /** Starts a generation, asking first when the diff would leave this machine. */
  async start(): Promise<void> {
    const block = this.block();
    const provider = this.provider;
    if (block || !provider) return;
    this.error = null;
    this.pendingReplace = null;
    if (needsCloudConfirmation(prefs.ai, this.path, provider)) {
      this.confirmingCloud = provider;
      return;
    }
    await this.run(provider);
  }

  /** The user accepted that the diff is sent to the provider's service. */
  async acceptCloud(): Promise<void> {
    const provider = this.confirmingCloud;
    this.confirmingCloud = null;
    if (!provider) return;
    const repo = repoAi(prefs.ai, this.path);
    updateRepoAi(this.path, { confirmed: [...repo.confirmed, provider] });
    await this.run(provider);
  }

  declineCloud(): void {
    this.confirmingCloud = null;
  }

  private async run(provider: AiProviderId): Promise<void> {
    const jobId = `ai-${Date.now()}-${++jobCounter}`;
    this.jobId = jobId;
    this.generating = true;
    this.summarized = false;
    try {
      const result = await aiGenerateCommitMessage(
        this.path,
        jobId,
        buildRequest(prefs.ai, provider),
      );
      if (this.jobId !== jobId) return;
      this.summarized = result.summarized;
      const draft = getRepoCommit(this.path);
      if (hasDraftText(draft.summary, draft.body)) this.pendingReplace = result;
      else this.apply(result);
    } catch (e) {
      if (this.jobId !== jobId) return;
      const info = aiErrorInfo(e);
      // Cancelling is not a failure.
      if (info.key !== "ai.error.cancelled") this.error = info;
    } finally {
      if (this.jobId === jobId) {
        this.generating = false;
        this.jobId = null;
      }
    }
  }

  private apply(message: AiGeneratedMessage): void {
    const draft = getRepoCommit(this.path);
    draft.setSummary(message.summary);
    draft.setBody(message.body);
  }

  /** Writes the held result over the typed message. */
  replace(): void {
    if (this.pendingReplace) this.apply(this.pendingReplace);
    this.pendingReplace = null;
  }

  keepMine(): void {
    this.pendingReplace = null;
  }

  async cancel(): Promise<void> {
    const id = this.jobId;
    if (!id) return;
    this.jobId = null;
    this.generating = false;
    try {
      await aiCancel(id);
    } catch {
      // The run ends on its own at the latest when it times out.
    }
  }

  dismissError(): void {
    this.error = null;
  }
}

// eslint-disable-next-line svelte/prefer-svelte-reactivity
const generators = new Map<string, RepoAi>();

export function getRepoAi(path: string): RepoAi {
  return getOrCreate(generators, path, () => new RepoAi(path));
}

/** Test helper. */
export function resetAi(): void {
  generators.clear();
}
