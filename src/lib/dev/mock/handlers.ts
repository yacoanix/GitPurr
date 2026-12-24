import type { CommitDetail, CommitBrief, FileChange, FileDiff, FileStatus } from "#lib/api/diff.ts";
import type { CommitRow, GraphMeta } from "#lib/api/graph.ts";
import type { BranchToDelete } from "#lib/api/ops.ts";
import type { HistoryEntry, HistoryPage } from "#lib/api/history.ts";
import type { RefsInfo } from "#lib/api/repo.ts";
import type { GitCheck, GitVersion } from "#lib/api/system.ts";
import { mockCancel, mockGenerate, mockProviders, type AiScenario } from "./ai";
import { mockCleanupList, mockDeleteBranches } from "./cleanup";
import { changeOf, makeDiff, sourceFor } from "./diffs";
import { HUGE_TOTAL, hugeIndex, hugeRow, hugeSha } from "./huge";
import { mockCancelOperation, mockNetworkOp, type NetScenario } from "./net";
import { mulberry32, pick } from "./prng";
import { AUTHORS, buildRepo, type MockRepo } from "./repo";
import { MockWip } from "./wip";

/** Options read from the page URL (`?mock=huge&git=old&update=1&lock=1`). */
export interface Scenario {
  /** Which repository the recent list leads to first; only informative. */
  name: string;
  git: "ok" | "missing" | "old";
  update: boolean;
  /** `?dup=1` reports another GitPurr install on the machine. */
  dup: boolean;
  lock: boolean;
  /** What the AI commit message mock reports. */
  ai: AiScenario;
  /** Milliseconds a mocked generation takes. */
  aiDelay: number;
  /** Extra latency (ms) of every write command, for capturing busy states. */
  delay: number;
  /** `?op=merge` reports a merge in progress. */
  op: "none" | "merge";
  /** `?enc=1` adds a Windows-1252 file to the working tree. */
  enc: boolean;
  /** `?wip=untracked` leaves only new untracked files in the working tree. */
  untrackedOnly: boolean;
  /**
   * `?identity=1`: the default repository is bound to a work account but commits with the
   * personal e-mail. `?identity=ambiguous`: two accounts on the host and the repo is unbound.
   */
  identity: "none" | "mismatch" | "ambiguous";

  /** Whether fetch, pull and push finish at once or stay pending until cancelled. */
  net: NetScenario;
}

interface Source {
  path: string;
  name: string;
  head: string;
  headSha: string;
  meta: GraphMeta;
  refs: RefsInfo;
  rowAt(index: number): CommitRow | undefined;
  indexOf(sha: string): number | null;
  wip: MockWip;
}

const GIT_OK: GitCheck = {
  available: true,
  version: "2.47.1",
  path: "C:/Program Files/Git/cmd/git.exe",
  meetsMinimum: true,
  minVersion: "2.25.0",
  identity: { name: "Ada Lovelace", email: "ada@example.dev" },
};

const FILE_POOL = [
  "src/lib/components/graph/GraphView.svelte",
  "src/lib/components/graph/draw.ts",
  "src/lib/components/diff/DiffView.svelte",
  "src/lib/components/layout/Sidebar.svelte",
  "src/lib/components/staging/StagingPanel.svelte",
  "src/lib/stores/graph.svelte.ts",
  "src/lib/stores/status.svelte.ts",
  "src/lib/api/graph.ts",
  "src/lib/api/status.ts",
  "src/lib/i18n/en.json",
  "src/lib/i18n/es.json",
  "src/lib/themes/dark.css",
  "src-tauri/src/git/graph.rs",
  "src-tauri/src/git/status.rs",
  "src-tauri/src/commands/graph.rs",
  "README.md",
  "package.json",
  "docs/architecture.md",
];

function hashOf(text: string): number {
  let h = 2166136261;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
  return h >>> 0;
}

function fromRepo(repo: MockRepo, wipClean: boolean): Source {
  return {
    path: repo.path,
    name: repo.name,
    head: repo.head,
    headSha: repo.headSha,
    meta: repo.meta,
    refs: repo.refs,
    rowAt: (i) => repo.rows[i],
    indexOf: (sha) => {
      const exact = repo.bySha.get(sha);
      if (exact !== undefined) return exact;
      const i = repo.rows.findIndex((r) => r.sha.startsWith(sha));
      return i < 0 ? null : i;
    },
    wip: new MockWip(wipClean),
  };
}

function hugeSource(path: string): Source {
  return {
    path,
    name: "linux-kernel-mirror",
    head: "main",
    headSha: hugeSha(0),
    meta: { total: HUGE_TOTAL, maxColumns: 2, headSha: hugeSha(0) },
    refs: {
      local: [
        {
          name: "main",
          sha: hugeSha(0),
          isHead: true,
          upstream: "origin/main",
          ahead: 0,
          behind: 0,
        },
      ],
      remotes: [{ remote: "origin", name: "main", fullName: "origin/main", sha: hugeSha(0) }],
      tags: [],
      stashes: [],
    },
    rowAt: (i) => (i >= 0 && i < HUGE_TOTAL ? hugeRow(i) : undefined),
    indexOf: hugeIndex,
    wip: new MockWip(true),
  };
}

const SMALL: Record<string, { name: string; seed: number; count: number }> = {
  "/mock/solo": { name: "notes-site", seed: 21, count: 48 },
  "/mock/dotfiles": { name: "dotfiles", seed: 22, count: 31 },
  "/mock/blog": { name: "blog", seed: 23, count: 64 },
};

const sources = new Map<string, Source>();

function sourceFor_(path: string): Source {
  const cached = sources.get(path);
  if (cached) return cached;
  let source: Source | null = null;
  if (path === "/mock/gitpurr") {
    source = fromRepo(buildRepo({ path, name: "gitpurr", seed: 1, count: 300 }), false);
  } else if (path === "/mock/huge") {
    source = hugeSource(path);
  } else if (SMALL[path]) {
    const s = SMALL[path];
    source = fromRepo(
      buildRepo({ path, name: s.name, seed: s.seed, count: s.count, linear: true }),
      true,
    );
  }
  if (!source) throw { kind: "git", message: `could not find repository at '${path}'` };
  sources.set(path, source);
  return source;
}

function filesOf(sha: string): { path: string; oldPath: string | null; status: FileStatus }[] {
  const rand = mulberry32(hashOf(sha));
  const count = 2 + Math.floor(rand() * 7);
  const picked = new Set<string>();
  while (picked.size < count) picked.add(pick(rand, FILE_POOL));
  return [...picked].sort().map((path, i) => {
    if (i === 1 && rand() < 0.5)
      return { path: `${path}.new`, oldPath: null, status: "added" as const };
    if (i === 2 && rand() < 0.4) return { path, oldPath: null, status: "deleted" as const };
    if (i === 3 && rand() < 0.4)
      return {
        path: path.replace(/(\.[a-z]+)$/, "_v2$1"),
        oldPath: path,
        status: "renamed" as const,
      };
    return { path, oldPath: null, status: "modified" as const };
  });
}

function commitDiff(sha: string, filePath: string, context: number): FileDiff {
  const file = filesOf(sha).find((f) => f.path === filePath) ?? {
    path: filePath,
    oldPath: null,
    status: "modified" as const,
  };
  const version = 1 + (hashOf(`${sha}${filePath}`) % 7);
  const base = sourceFor(file.oldPath ?? file.path);
  const changed = sourceFor(file.oldPath ?? file.path, version);
  if (file.status === "added") return makeDiff(file.path, null, "added", [], changed, context);
  if (file.status === "deleted") return makeDiff(file.path, null, "deleted", base, [], context);
  return makeDiff(file.path, file.oldPath, file.status, base, changed, context);
}

function detailOf(source: Source, sha: string): CommitDetail {
  const i = source.indexOf(sha);
  const row = i === null ? undefined : source.rowAt(i);
  if (!row) throw { kind: "git", message: `commit ${sha} not found` };
  const files: FileChange[] = filesOf(row.sha).map((f) => changeOf(commitDiff(row.sha, f.path, 3)));
  const body = row.summary.startsWith("Merge")
    ? ""
    : "Keeps the behaviour consistent between the graph and the detail panel.\n\nThe change was exercised manually on a repository with a few hundred commits.";
  return {
    sha: row.sha,
    summary: row.summary,
    body: i !== null && i % 3 === 0 ? body : "",
    authorName: row.authorName,
    authorEmail: row.authorEmail,
    authorTime: row.authorTime,
    committerName: row.authorName,
    committerEmail: row.authorEmail,
    committerTime: row.committerTime,
    parents: row.parents,
    files,
    stats: {
      filesChanged: files.length,
      additions: files.reduce((n, f) => n + f.additions, 0),
      deletions: files.reduce((n, f) => n + f.deletions, 0),
    },
  };
}

function brief(row: CommitRow): CommitBrief {
  return {
    sha: row.sha,
    shortSha: row.shortSha,
    summary: row.summary,
    authorName: row.authorName,
    authorTime: row.authorTime,
  };
}

const TREE_DIRS = [
  "src/lib/components/graph",
  "src/lib/components/diff",
  "src/lib/components/layout",
  "src/lib/components/staging",
  "src/lib/components/settings",
  "src/lib/components/common",
  "src/lib/stores",
  "src/lib/api",
  "src/lib/themes",
  "src/lib/i18n",
  "src-tauri/src/git",
  "src-tauri/src/commands",
  "src-tauri/tests",
  "docs/guides",
  "scripts",
  "assets/icons",
];
const TREE_NAMES = [
  "index",
  "graph",
  "status",
  "diff",
  "history",
  "layout",
  "select",
  "format",
  "dialogs",
  "prefs",
  "remote",
  "stash",
  "theme",
  "worktree",
  "search",
  "blame",
];
const TREE_EXT = ["ts", "svelte", "rs", "css", "json", "md", "test.ts", "svg"];

/** About two thousand tracked paths in tree order. */
function repoFiles(): string[] {
  const out = new Set<string>(["README.md", "package.json", "CHANGELOG.md", "LICENSE"]);
  out.add("src/lib/components/graph/GraphView.svelte");
  out.add("src/lib/stores/graph.svelte.ts");
  out.add("src/lib/api/graph.ts");
  for (const dir of TREE_DIRS)
    for (const name of TREE_NAMES) for (const ext of TREE_EXT) out.add(`${dir}/${name}.${ext}`);
  for (let i = 0; out.size < 2000; i++)
    out.add(`assets/screenshots/capture-${String(i).padStart(4, "0")}.png`);
  return [...out].sort();
}

function historyOf(
  source: Source,
  filePath: string,
  startSha: string | null,
  scanned: number,
  limit: number,
): HistoryPage {
  const entries: HistoryEntry[] = [];
  let i = startSha ? (source.indexOf(startSha) ?? 0) : 0;
  i = Math.max(i, scanned);
  const total = source.meta.total;
  for (; i < total && entries.length < limit; i++) {
    const row = source.rowAt(i);
    if (!row || row.isStash) continue;
    const salt = hashOf(`${row.sha}${filePath}`);
    if (salt % 6 !== 0 && i !== total - 1) continue;
    const last = i === total - 1;
    const diff = commitDiff(row.sha, filePath, 3);
    const { additions, deletions } = changeOf(diff);
    entries.push({
      sha: row.sha,
      shortSha: row.shortSha,
      summary: row.summary,
      authorName: row.authorName,
      authorTime: row.authorTime,
      path: filePath,
      oldPath: salt % 11 === 0 ? `${filePath}.bak` : null,
      status: last ? "added" : "modified",
      additions,
      deletions,
    });
  }
  return { entries, hasMore: i < total, scanned: i, nextPath: filePath };
}

export interface MockState {
  scenario: Scenario;
  lockActive: boolean;
}

type Args = Record<string, unknown>;
type Handler = (args: Args) => unknown;

const str = (v: unknown): string => (typeof v === "string" ? v : "");
const num = (v: unknown, fallback: number): number => (typeof v === "number" ? v : fallback);

const WORK_IDENTITY = { name: "Ada Lovelace", email: "ada@work.example" };
const GLOBAL_IDENTITY = { name: "Ada Lovelace", email: "ada@example.dev" };

export function createHandlers(state: MockState): Record<string, Handler> {
  /** Set once "use the account identity" was applied to the mocked repository. */
  let identityFixed = false;
  /** Account the mocked repository is bound to (the mismatch scenario starts bound). */
  let boundAccount: string | null = state.scenario.identity === "mismatch" ? "gh-2" : null;
  const effectiveIdentity = () => (identityFixed ? WORK_IDENTITY : GLOBAL_IDENTITY);
  const src = (a: Args): Source => {
    const source = sourceFor_(str(a.path ?? a.repoPath));
    if (state.scenario.enc) source.wip.addEncodingFixture();
    if (state.scenario.untrackedOnly) source.wip.keepOnlyUntracked();
    return source;
  };
  const gitCheck = (): GitCheck => {
    if (state.scenario.git === "missing")
      return {
        available: false,
        version: null,
        path: null,
        meetsMinimum: false,
        minVersion: "2.25.0",
        identity: { name: null, email: null },
      };
    if (state.scenario.git === "old") return { ...GIT_OK, version: "2.20.1", meetsMinimum: false };
    return GIT_OK;
  };
  const gitVersion = (): GitVersion => {
    const c = gitCheck();
    return {
      path: c.path ?? "",
      version: c.version ?? "",
      customPath: null,
      meetsMinimum: c.meetsMinimum,
      minVersion: c.minVersion,
    };
  };
  const guardLock = (): void => {
    if (state.lockActive)
      throw {
        kind: "indexLocked",
        message: "Unable to create '/mock/gitpurr/.git/index.lock': File exists.",
      };
  };

  return {
    // App and system
    app_info: () => ({ name: "GitPurr", version: "0.16.0-beta.1" }),
    diagnostics_report: () => "GitPurr diagnostics\n(mock)",
    open_log_folder: () => null,
    log_frontend_error: () => null,
    get_launch_paths: () => [],
    get_recent_repos: () => {
      const now = Math.floor(Date.now() / 1000);
      return [
        { path: "/mock/gitpurr", name: "gitpurr", lastOpened: now - 600 },
        { path: "/mock/solo", name: "notes-site", lastOpened: now - 86400 },
        { path: "/mock/huge", name: "linux-kernel-mirror", lastOpened: now - 3 * 86400 },
        { path: "/mock/blog", name: "blog", lastOpened: now - 9 * 86400 },
        { path: "/mock/dotfiles", name: "dotfiles", lastOpened: now - 40 * 86400 },
      ];
    },
    remove_recent_repo: () => null,
    git_check: gitCheck,
    git_recheck: gitCheck,
    git_version: gitVersion,
    git_identity: () => ({
      global: { name: "Ada Lovelace", email: "ada@example.dev" },
      local: null,
    }),
    set_git_identity: () => null,
    set_repo_identity: () => {
      identityFixed = true;
      return null;
    },
    set_account_identity: () => null,
    account_emails: () => [
      { email: "ada@work.example", primary: true, verified: true, noreply: false },
      { email: "ada@example.dev", primary: false, verified: true, noreply: false },
      {
        email: "4821+ada-work@users.noreply.github.com",
        primary: false,
        verified: true,
        noreply: true,
      },
    ],
    repo_account: () => boundAccount,
    set_repo_account: (a) => {
      boundAccount = typeof a.accountId === "string" ? a.accountId : null;
      return null;
    },
    fill_missing_identities: () => 0,
    repo_identity_status: (a) => {
      const effective = effectiveIdentity();
      const local = identityFixed ? WORK_IDENTITY : { name: null, email: null };
      const base = {
        accountId: null,
        accountLabel: null,
        expected: null,
        effective,
        local,
        matches: true,
        ambiguous: false,
        bound: null,
        candidates: [] as unknown[],
      };
      if (state.scenario.identity === "none" || str(a.path) !== "/mock/gitpurr") return base;
      const candidates = [
        {
          accountId: "gh-1",
          username: "ada",
          label: "@ada · github.com",
          identity: GLOBAL_IDENTITY,
        },
        {
          accountId: "gh-2",
          username: "ada-work",
          label: "@ada-work · github.com",
          identity: WORK_IDENTITY,
        },
      ];
      const owner = candidates.find((c) => c.accountId === boundAccount);
      if (!owner) return { ...base, ambiguous: true, candidates };
      return {
        ...base,
        accountId: owner.accountId,
        accountLabel: owner.label,
        expected: owner.identity,
        matches: effective.email === owner.identity.email,
        bound: owner.accountId,
        candidates,
      };
    },
    git_install_plan: () => ({ method: "winget", command: null }),
    default_clone_folder: () => "C:/Users/ada/Projects",
    list_local_clones: () => [],
    list_account_namespaces: () => [
      { id: "acme", slug: "acme", name: "Acme Corp", avatarUrl: null, kind: "workspace" },
      { id: "labs", slug: "labs", name: "Ada Labs", avatarUrl: null, kind: "workspace" },
    ],
    list_account_repos: () => ({
      page: 1,
      hasMore: false,
      repos: ["gitpurr", "notes-site", "analytical-engine", "dotfiles"].map((name, i) => ({
        name,
        fullName: `ada/${name}`,
        owner: "ada",
        description: i % 2 ? null : "A sample repository for the visual review.",
        private: i % 2 === 1,
        cloneHttps: `https://bitbucket.org/ada/${name}.git`,
        cloneSsh: null,
        defaultBranch: "main",
        updatedAt: "2026-12-01T10:00:00Z",
        webUrl: `https://bitbucket.org/ada/${name}`,
        fork: false,
        archived: false,
        language: "TypeScript",
        stars: null,
        topics: [],
      })),
    }),
    update_needs_elevation: () => false,
    update_uses_backend: () => false,
    find_other_installs: () =>
      state.scenario.dup
        ? [{ path: "C:\\Program Files\\GitPurr", version: "0.18.0", mode: "allUsers" }]
        : [],
    list_accounts: () => [
      {
        id: "gh-1",
        provider: "github",
        host: "github.com",
        username: "ada",
        displayName: "Ada Lovelace",
        avatarUrl: null,
        createdAt: 1_699_000_000,
        useForGit: true,
        isDefault: true,
        authKind: "oauth",
        needsReauth: false,
        commitIdentity: GLOBAL_IDENTITY,
      },
      ...(state.scenario.identity !== "none"
        ? [
            {
              id: "gh-2",
              provider: "github",
              host: "github.com",
              username: "ada-work",
              displayName: "Ada Lovelace",
              avatarUrl: null,
              createdAt: 1_699_500_000,
              useForGit: true,
              isDefault: false,
              authKind: "token",
              needsReauth: false,
              commitIdentity: WORK_IDENTITY,
            },
          ]
        : []),
      {
        id: "bb-1",
        provider: "bitbucket",
        host: "bitbucket.org",
        username: "ada",
        displayName: "Ada Lovelace",
        avatarUrl: null,
        createdAt: 1_700_000_000,
        useForGit: true,
        isDefault: true,
        authKind: "oauth",
        needsReauth: false,
      },
      {
        id: "bb-2",
        provider: "bitbucket",
        host: "bitbucket.org",
        username: "ada-work",
        displayName: "Ada Lovelace (work account with a long name)",
        avatarUrl: null,
        createdAt: 1_700_000_100,
        useForGit: true,
        isDefault: false,
        authKind: "oauth",
        needsReauth: false,
      },
    ],
    oauth_available: () => false,
    "plugin:updater|check": () =>
      state.scenario.update
        ? {
            rid: 1,
            currentVersion: "0.16.0-beta.1",
            version: "0.17.0",
            date: "2026-12-01T10:00:00Z",
            body: "Line selection in the staging diff.\nFaster graph scrolling.",
            rawJson: {},
          }
        : null,
    "plugin:dialog|open": () => null,
    "plugin:opener|open_url": () => null,

    // Repository
    open_repository: (a) => {
      const s = sourceFor_(str(a.path));
      return { path: s.path, name: s.name, head: s.head, headSha: s.headSha, isDetached: false };
    },
    watch_repo: () => null,
    unwatch_repo: () => null,
    list_refs: (a) => src(a).refs,
    list_cleanup_candidates: (a) =>
      mockCleanupList(src(a).refs, typeof a.base === "string" ? a.base : null),
    delete_branches: (a) => mockDeleteBranches(a.branches as BranchToDelete[]),
    list_remotes: (a) =>
      src(a).path === "/mock/gitpurr"
        ? [
            {
              name: "origin",
              fetchUrl: "https://github.com/example/gitpurr.git",
              pushUrl: "https://github.com/example/gitpurr.git",
            },
            {
              name: "upstream",
              fetchUrl: "https://github.com/upstream/gitpurr.git",
              pushUrl: "https://github.com/upstream/gitpurr.git",
            },
          ]
        : [
            {
              name: "origin",
              fetchUrl: "git@github.com:example/repo.git",
              pushUrl: "git@github.com:example/repo.git",
            },
          ],
    list_submodules: () => [],
    list_worktrees: () => [],
    repo_hosting_info: () => null,
    list_pull_requests: () => [],
    get_operation_state: () =>
      state.scenario.op === "merge"
        ? { kind: "merge", conflictedFiles: [], head: "develop", onto: "feature/graph-lanes" }
        : { kind: "none", conflictedFiles: [], head: null, onto: null },
    get_undo_info: () => ({ undo: null, redo: null, dirty: false }),
    get_last_commit_message: () => null,
    get_commit_template_info: () => effectiveIdentity(),
    get_tag_details: (a) => ({
      name: str(a.name),
      annotated: true,
      targetSha: src(a).refs.tags.find((t) => t.name === a.name)?.sha ?? "",
      taggerName: AUTHORS[0].name,
      taggerEmail: AUTHORS[0].email,
      taggerTime: Math.floor(Date.now() / 1000) - 86400 * 12,
      message: `Release ${str(a.name)}\n\nSee the changelog for the full list of changes.`,
    }),

    // Graph
    load_graph: (a) => src(a).meta,
    load_graph_preview: () => null,
    unload_graph: () => null,
    get_graph_rows: (a) => {
      const s = src(a);
      const offset = Math.max(0, num(a.offset, 0));
      const limit = Math.min(num(a.limit, 200), 1000);
      const out: CommitRow[] = [];
      for (let i = offset; i < Math.min(s.meta.total, offset + limit); i++) {
        const row = s.rowAt(i);
        if (row) out.push(row);
      }
      return out;
    },
    find_commit_row: (a) => src(a).indexOf(str(a.sha)),
    resolve_commit: (a) => {
      const s = src(a);
      const q = str(a.query);
      const i = s.indexOf(q);
      if (i !== null) return s.rowAt(i)?.sha ?? null;
      return (
        s.refs.local.find((b) => b.name === q)?.sha ??
        s.refs.tags.find((t) => t.name === q)?.sha ??
        null
      );
    },
    search_commits: (a) => {
      const s = src(a);
      const q = str(a.query).toLowerCase();
      const out: number[] = [];
      const limit = num(a.limit, 500);
      for (let i = 0; i < s.meta.total && out.length < limit; i++) {
        const r = s.rowAt(i);
        if (
          r &&
          (r.summary.toLowerCase().includes(q) ||
            r.authorName.toLowerCase().includes(q) ||
            r.sha.startsWith(q))
        )
          out.push(i);
      }
      return out;
    },

    // Commit detail and diffs
    get_commit_detail: (a) => detailOf(src(a), str(a.sha)),
    get_file_diff: (a) => commitDiff(str(a.sha), str(a.filePath), num(a.contextLines, 3)),
    get_compare_detail: (a) => {
      const s = src(a);
      const from = s.rowAt(s.indexOf(str(a.from)) ?? 0);
      const to = s.rowAt(s.indexOf(str(a.to)) ?? 0);
      if (!from || !to) throw { kind: "git", message: "commit not found" };
      const detail = detailOf(s, to.sha);
      return { from: brief(from), to: brief(to), files: detail.files, stats: detail.stats };
    },
    get_compare_file_diff: (a) => commitDiff(str(a.to), str(a.filePath), num(a.contextLines, 3)),
    get_stash_untracked: () => [],

    // Network
    fetch: (a) => mockNetworkOp(typeof a.jobId === "string" ? a.jobId : null, state.scenario.net),
    pull: (a) => mockNetworkOp(typeof a.jobId === "string" ? a.jobId : null, state.scenario.net),
    push: (a) => mockNetworkOp(typeof a.jobId === "string" ? a.jobId : null, state.scenario.net),
    cancel_operation: (a) => mockCancelOperation(str(a.id)),

    // Working tree
    ai_detect_providers: () => mockProviders(state.scenario.ai),
    ai_generate_commit_message: (a) =>
      mockGenerate(str(a.jobId), state.scenario.ai, state.scenario.aiDelay),
    ai_cancel: (a) => mockCancel(str(a.jobId)),
    get_status: (a) => src(a).wip.status(),
    get_working_diff: (a) =>
      src(a).wip.diff(
        str(a.filePath),
        a.staged === true,
        num(a.contextLines, 3),
        (a.encoding as { mode?: string } | undefined)?.mode ?? "auto",
      ),
    stage_files: (a) => {
      guardLock();
      src(a).wip.stage((a.paths as string[]) ?? []);
    },
    unstage_files: (a) => src(a).wip.unstage((a.paths as string[]) ?? []),
    stage_all: (a) => {
      guardLock();
      src(a).wip.stageAll();
    },
    unstage_all: (a) => src(a).wip.unstageAll(),
    discard_files: (a) => src(a).wip.discard((a.paths as string[]) ?? []),
    discard_all_changes: (a) => {
      src(a).wip.discardAll(a.includeUntracked === true);
      return "gitpurr: backup before discarding all changes";
    },
    apply_patch_selection: (a) => {
      const s = src(a);
      const file = [str(a.filePath)];
      if (a.action === "stage") s.wip.stage(file);
      else if (a.action === "unstage") s.wip.unstage(file);
      else s.wip.discard(file);
    },
    remove_index_lock: () => {
      state.lockActive = false;
    },

    // File history
    list_repo_files: () => repoFiles(),
    get_file_history: (a) =>
      historyOf(
        src(a),
        str(a.filePath),
        typeof a.startSha === "string" ? a.startSha : null,
        num(a.scanned, 0),
        num(a.limit, 40),
      ),
  };
}
