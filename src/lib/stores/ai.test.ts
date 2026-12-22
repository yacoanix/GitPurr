import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("#lib/api/ai.ts", () => ({
  aiCancel: vi.fn(async () => true),
  aiDetectProviders: vi.fn(async () => []),
  aiGenerateCommitMessage: vi.fn(),
}));
const statusState = { staged: [{ path: "a.txt" }] as object[] };
vi.mock("#lib/stores/status.svelte.ts", () => ({ getRepoStatus: vi.fn(() => statusState) }));
vi.mock("#lib/stores/commit.svelte.ts", () => {
  const draft = {
    summary: "",
    body: "",
    setSummary(v: string) {
      draft.summary = v;
    },
    setBody(v: string) {
      draft.body = v;
    },
  };
  return { getRepoCommit: vi.fn(() => draft) };
});

import * as api from "#lib/api/ai.ts";
import { getRepoCommit } from "#lib/stores/commit.svelte.ts";
import { defaultAiPrefs } from "./ai";
import {
  aiErrorInfo,
  buildRequest,
  effectiveProvider,
  generateBlock,
  hasDraftText,
  isCloudProvider,
  isLoopbackUrl,
  needsCloudConfirmation,
  parseAiPrefs,
} from "./ai";
import { getRepoAi, resetAi, setAiEnabled, setAiProvider, updateRepoAi } from "./ai.svelte";
import { prefs } from "./prefs.svelte";

const PATH = "/repo";

describe("ai preferences", () => {
  it("is off by default and ignores invalid stored data", () => {
    expect(defaultAiPrefs().enabled).toBe(false);
    const p = parseAiPrefs({
      enabled: "yes",
      provider: "gpt",
      language: "fr",
      repos: {
        "/r": { disabled: false, provider: "ollama", confirmed: ["claude", "x"] },
        "/bad": 3,
      },
    });
    expect(p.enabled).toBe(false);
    expect(p.provider).toBeNull();
    expect(p.language).toBe("auto");
    expect(p.repos["/r"]).toEqual({ disabled: false, provider: "ollama", confirmed: ["claude"] });
    expect(p.repos["/bad"]).toBeUndefined();
    expect(parseAiPrefs(null)).toEqual(defaultAiPrefs());
  });

  it("tells local from cloud providers", () => {
    const p = defaultAiPrefs();
    expect(isCloudProvider(p, "claude")).toBe(true);
    expect(isCloudProvider(p, "custom")).toBe(true);
    expect(isCloudProvider(p, "ollama")).toBe(false);
    expect(isCloudProvider(p, "lmstudio")).toBe(false);
    p.ollamaUrl = "http://192.168.1.5:11434";
    expect(isCloudProvider(p, "ollama")).toBe(true);
    expect(isLoopbackUrl("http://localhost:1234/v1")).toBe(true);
    expect(isLoopbackUrl("nonsense")).toBe(false);
  });

  it("ignores the old opt-in repository switch so stored repos are not blocked", () => {
    const p = parseAiPrefs({
      enabled: true,
      provider: "ollama",
      repos: { [PATH]: { enabled: false, provider: null, confirmed: [] } },
    });
    expect(generateBlock(p, PATH, 1, false)).toBeNull();
  });

  it("uses the repository provider before the global one", () => {
    const p = defaultAiPrefs();
    p.provider = "claude";
    expect(effectiveProvider(p, PATH)).toBe("claude");
    p.repos[PATH] = { disabled: false, provider: "ollama", confirmed: [] };
    expect(effectiveProvider(p, PATH)).toBe("ollama");
  });

  it("computes why generating is blocked", () => {
    const p = defaultAiPrefs();
    expect(generateBlock(p, PATH, 1, false)).toBe("off");
    p.enabled = true;
    // A repository with no stored settings works as soon as the master switch is on.
    expect(generateBlock(p, PATH, 1, false)).toBe("noProvider");
    p.repos[PATH] = { disabled: true, provider: null, confirmed: [] };
    expect(generateBlock(p, PATH, 1, false)).toBe("off");
    p.repos[PATH] = { disabled: false, provider: null, confirmed: [] };
    expect(generateBlock(p, PATH, 1, false)).toBe("noProvider");
    p.provider = "ollama";
    expect(generateBlock(p, PATH, 0, false)).toBe("nothingStaged");
    expect(generateBlock(p, PATH, 2, true)).toBe("busy");
    expect(generateBlock(p, PATH, 2, false)).toBeNull();
  });

  it("asks for the cloud confirmation once per repository and provider", () => {
    const p = defaultAiPrefs();
    expect(needsCloudConfirmation(p, PATH, "claude")).toBe(true);
    expect(needsCloudConfirmation(p, PATH, "ollama")).toBe(false);
    p.repos[PATH] = { disabled: false, provider: null, confirmed: ["claude"] };
    expect(needsCloudConfirmation(p, PATH, "claude")).toBe(false);
    expect(needsCloudConfirmation(p, PATH, "codex")).toBe(true);
    expect(needsCloudConfirmation(p, "/other", "claude")).toBe(true);
  });

  it("detects typed text and builds requests", () => {
    expect(hasDraftText("", "  ")).toBe(false);
    expect(hasDraftText("fix", "")).toBe(true);
    const p = defaultAiPrefs();
    p.language = "es";
    p.ollamaModel = "qwen3:8b";
    p.customCommand = "my-llm";
    expect(buildRequest(p, "ollama")).toEqual({
      provider: "ollama",
      model: "qwen3:8b",
      baseUrl: "http://127.0.0.1:11434",
      customCommand: null,
      language: "spanish",
    });
    expect(buildRequest(p, "custom").customCommand).toBe("my-llm");
    expect(buildRequest(p, "claude").baseUrl).toBeNull();
  });

  it("maps errors to messages", () => {
    expect(aiErrorInfo({ kind: "auth", message: "x" })).toEqual({
      key: "ai.error.auth",
      detail: "x",
    });
    expect(aiErrorInfo({ kind: "aiBrokenTool", message: "p" }).key).toBe("ai.error.aiBrokenTool");
    expect(aiErrorInfo({ kind: "git", message: "y" }).key).toBe("ai.error.other");
    expect(aiErrorInfo("boom")).toEqual({ key: "ai.error.other", detail: "boom" });
  });
});

describe("RepoAi", () => {
  const storage = new Map<string, string>();
  beforeEach(() => {
    storage.clear();
    vi.stubGlobal("localStorage", {
      getItem: (k: string) => storage.get(k) ?? null,
      setItem: (k: string, v: string) => void storage.set(k, v),
      removeItem: (k: string) => void storage.delete(k),
    });
    resetAi();
    Object.assign(prefs.ai, defaultAiPrefs());
    prefs.ai.repos = {};
    statusState.staged = [{ path: "a.txt" }];
    const draft = getRepoCommit(PATH);
    draft.summary = "";
    draft.body = "";
    vi.mocked(api.aiGenerateCommitMessage)
      .mockReset()
      .mockResolvedValue({ summary: "feat: x", body: "why", summarized: true });
    setAiEnabled(true);
    updateRepoAi(PATH, { disabled: false });
  });

  it("turns the feature on when a tool is chosen", () => {
    setAiEnabled(false);
    setAiProvider("ollama");
    expect(prefs.ai.enabled).toBe(true);
    expect(getRepoAi(PATH).block()).toBeNull();
  });

  it("does nothing until a provider is chosen", async () => {
    const ai = getRepoAi(PATH);
    expect(ai.block()).toBe("noProvider");
    await ai.start();
    expect(api.aiGenerateCommitMessage).not.toHaveBeenCalled();
  });

  it("fills an empty message from a local provider without any warning", async () => {
    setAiProvider("ollama");
    const ai = getRepoAi(PATH);
    await ai.start();
    expect(ai.confirmingCloud).toBeNull();
    expect(api.aiGenerateCommitMessage).toHaveBeenCalledOnce();
    const draft = getRepoCommit(PATH);
    expect(draft.summary).toBe("feat: x");
    expect(draft.body).toBe("why");
    expect(ai.summarized).toBe(true);
  });

  it("warns the first time a cloud provider is used, and remembers the answer", async () => {
    setAiProvider("claude");
    const ai = getRepoAi(PATH);
    await ai.start();
    expect(ai.confirmingCloud).toBe("claude");
    expect(api.aiGenerateCommitMessage).not.toHaveBeenCalled();
    ai.declineCloud();
    expect(ai.confirmingCloud).toBeNull();
    await ai.start();
    await ai.acceptCloud();
    expect(api.aiGenerateCommitMessage).toHaveBeenCalledOnce();
    expect(prefs.ai.repos[PATH].confirmed).toEqual(["claude"]);
    // The second run goes straight through.
    await ai.start();
    expect(ai.confirmingCloud).toBeNull();
    expect(api.aiGenerateCommitMessage).toHaveBeenCalledTimes(2);
  });

  it("asks before replacing what the user typed", async () => {
    setAiProvider("ollama");
    const draft = getRepoCommit(PATH);
    draft.setSummary("my own subject");
    const ai = getRepoAi(PATH);
    await ai.start();
    expect(draft.summary).toBe("my own subject");
    expect(ai.pendingReplace?.summary).toBe("feat: x");
    ai.keepMine();
    expect(draft.summary).toBe("my own subject");
    await ai.start();
    ai.replace();
    expect(draft.summary).toBe("feat: x");
    expect(ai.pendingReplace).toBeNull();
  });

  it("shows failures and hides cancellations", async () => {
    setAiProvider("ollama");
    const ai = getRepoAi(PATH);
    vi.mocked(api.aiGenerateCommitMessage).mockRejectedValueOnce({
      kind: "timeout",
      message: "slow",
    });
    await ai.start();
    expect(ai.error?.key).toBe("ai.error.timeout");
    vi.mocked(api.aiGenerateCommitMessage).mockRejectedValueOnce({
      kind: "cancelled",
      message: "cancelled",
    });
    await ai.start();
    expect(ai.error).toBeNull();
    expect(ai.generating).toBe(false);
  });

  it("cancels a running generation", async () => {
    setAiProvider("ollama");
    let release: (m: api.AiGeneratedMessage) => void = () => {};
    vi.mocked(api.aiGenerateCommitMessage).mockReturnValueOnce(
      new Promise((resolve) => (release = resolve)),
    );
    const ai = getRepoAi(PATH);
    const run = ai.start();
    expect(ai.generating).toBe(true);
    expect(ai.block()).toBe("busy");
    await ai.cancel();
    expect(api.aiCancel).toHaveBeenCalledOnce();
    expect(ai.generating).toBe(false);
    release({ summary: "late", body: "", summarized: false });
    await run;
    expect(getRepoCommit(PATH).summary).toBe("");
  });

  it("is blocked when nothing is staged", () => {
    setAiProvider("ollama");
    statusState.staged = [];
    expect(getRepoAi(PATH).block()).toBe("nothingStaged");
  });
});
