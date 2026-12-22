import type { CommitRow, GraphMeta, RefLabel } from "#lib/api/graph.ts";
import type { RefsInfo } from "#lib/api/repo.ts";
import { computeLayout } from "./layout";
import { fakeSha, mulberry32, pick } from "./prng";

export const AUTHORS = [
  { name: "Ada Lovelace", email: "ada@example.dev" },
  { name: "Grace Hopper", email: "grace@example.dev" },
  { name: "Linus Pardo", email: "linus@example.dev" },
  { name: "Margarita Salas", email: "marga@example.dev" },
  { name: "Alan Turing", email: "alan@example.dev" },
  { name: "Katherine Johnson", email: "katherine@example.dev" },
] as const;

const TYPES = ["feat", "fix", "refactor", "perf", "docs", "test", "chore", "build", "ci"] as const;
const SCOPES = ["graph", "staging", "branches", "remotes", "stash", "diff", "ui", "core", "i18n"];
const SUBJECTS = [
  "render lane connectors on the canvas",
  "keep the selection when the graph reloads",
  "show ahead and behind counters in the sidebar",
  "avoid flicker while scrolling the history",
  "handle renamed files in the commit detail",
  "cache decoded rows per page",
  "add keyboard navigation to the file list",
  "debounce the file watcher events",
  "translate the settings dialog to Spanish",
  "fix off-by-one in the hunk header",
  "stop reloading the diff on every focus",
  "group remote branches by remote name",
  "validate branch names before creating them",
  "persist column widths between sessions",
  "use theme variables for the diff colors",
  "report fetch progress in the status bar",
  "drop the unused clone helper",
  "make the context menu close on blur",
  "highlight search matches in the message column",
  "update the tab title after a checkout",
];
const BODIES = [
  "",
  "",
  "",
  "The previous behaviour made the list jump back to the top after every refresh.\n\nKeep the scroll offset and the selection by sha instead of by index.",
  "Closes the long standing report about slow scrolling on large repositories.",
];
const FEATURES = [
  "graph-lanes",
  "staging-hunks",
  "diff-split",
  "settings-theme",
  "blame-view",
  "stash-ui",
  "i18n-es",
  "remote-oauth",
  "tab-drag",
  "search-bar",
];

interface Draft {
  sha: string;
  parents: string[];
  author: number;
  time: number;
  summary: string;
  body: string;
  isStash?: boolean;
}

export interface MockRepo {
  path: string;
  name: string;
  head: string;
  headSha: string;
  commits: Draft[];
  rows: CommitRow[];
  meta: GraphMeta;
  refs: RefsInfo;
  bySha: Map<string, number>;
}

export interface RepoOptions {
  path: string;
  name: string;
  seed: number;
  count: number;
  /** Only `main`, no side branches (checks lane centering). */
  linear?: boolean;
}

function message(rand: () => number): { summary: string; body: string } {
  const type = pick(rand, TYPES);
  const scope = pick(rand, SCOPES);
  return {
    summary: `${type}(${scope}): ${pick(rand, SUBJECTS)}`,
    body: pick(rand, BODIES),
  };
}

/** Builds a deterministic repository with branches, merges, tags, remotes and a stash. */
export function buildRepo(opts: RepoOptions): MockRepo {
  const rand = mulberry32(opts.seed);
  const created: Draft[] = [];
  const now = Math.floor(Date.now() / 1000);
  const total = opts.count;
  const add = (parents: string[], summary?: string): string => {
    const i = created.length;
    const m = message(rand);
    created.push({
      sha: fakeSha(opts.seed, i),
      parents,
      author: Math.floor(rand() * AUTHORS.length),
      // Oldest first; the gaps shrink so the recent history looks busier.
      time: now - Math.round((total - i) * (2400 + rand() * 9000)) - 1500,
      summary: summary ?? m.summary,
      body: summary ? "" : m.body,
    });
    return created[i].sha;
  };

  const tags: { name: string; sha: string }[] = [];
  const tips: Record<string, string> = {};
  const staleBranches: string[] = [];
  const open: { name: string; tip: string; commits: number }[] = [];
  tips.main = add([], "chore: initial commit");

  if (opts.linear) {
    while (created.length < total) tips.main = add([tips.main]);
    tags.push({ name: "v0.1.0", sha: created[Math.floor(total / 2)].sha });
    return finish(opts, created, tips, tags, [], "main");
  }

  tips.develop = add([tips.main], "chore: branch off develop");
  let version = 1;
  let lastRelease = 0;
  let hotfixDone = false;
  const tailStart = total - 34;
  while (created.length < total) {
    const r = rand();
    const n = created.length;
    if (n < tailStart && r < 0.14 && open.length < 4) {
      const name = FEATURES.find((f) => !open.some((o) => o.name === `feature/${f}`));
      if (name) open.push({ name: `feature/${name}`, tip: tips.develop, commits: 0 });
      continue;
    }
    const mergeable = open.find((f) => f.commits >= 4);
    if (n < tailStart && r < 0.2 && mergeable) {
      tips.develop = add(
        [tips.develop, mergeable.tip],
        `Merge branch '${mergeable.name}' into develop`,
      );
      open.splice(open.indexOf(mergeable), 1);
      if (rand() < 0.25) staleBranches.push(mergeable.name);
      continue;
    }
    if (n < tailStart && n - lastRelease > 60) {
      tips.main = add([tips.main, tips.develop], "Merge branch 'develop' into main");
      tags.push({ name: `v0.${version++}.0`, sha: tips.main });
      lastRelease = n;
      continue;
    }
    if (!hotfixDone && n > total / 2) {
      hotfixDone = true;
      const fix = add([tips.main], "fix(core): crash when opening an empty repository");
      tips.main = add([tips.main, fix], "Merge branch 'hotfix/0.1.1' into main");
      tags.push({ name: "v0.1.1", sha: tips.main });
      tips.develop = add([tips.develop, tips.main], "Merge branch 'main' into develop");
      continue;
    }
    const targets = [{ develop: true }, ...open];
    const t = targets[Math.floor(rand() * targets.length)] ?? targets[0];
    if ("develop" in t) tips.develop = add([tips.develop]);
    else {
      t.tip = add([t.tip]);
      t.commits++;
    }
  }
  for (const f of open) tips[f.name] = f.tip;
  for (const s of staleBranches) tips[s] = created[Math.floor(total * 0.4)].sha;
  tags.push({ name: "v0.3.0-beta.1", sha: tips.develop });
  return finish(
    opts,
    created,
    tips,
    tags,
    open.map((f) => f.name),
    "develop",
  );
}

function label(name: string, kind: RefLabel["kind"], isCurrent = false): RefLabel {
  return { name, kind, isCurrent };
}

function finish(
  opts: RepoOptions,
  created: Draft[],
  tips: Record<string, string>,
  tags: { name: string; sha: string }[],
  openFeatures: string[],
  head: string,
): MockRepo {
  const byShaCreated = new Map(created.map((c, i) => [c.sha, i]));
  const firstParent = (sha: string, steps: number): string => {
    let cur = sha;
    for (let i = 0; i < steps; i++) cur = created[byShaCreated.get(cur) ?? 0].parents[0] ?? cur;
    return cur;
  };

  const display = created.slice().reverse();
  // A stash sits right above the commit it was made on.
  let stashSha: string | null = null;
  if (!opts.linear) {
    const base = firstParent(tips[head], 6);
    stashSha = fakeSha(opts.seed, 99_999);
    const at = display.findIndex((c) => c.sha === base);
    display.splice(at, 0, {
      sha: stashSha,
      parents: [base],
      author: 0,
      time: display[at].time + 600,
      summary: "WIP on develop: experiment with lane colors",
      body: "",
      isStash: true,
    });
  }
  const index = new Map(display.map((c, i) => [c.sha, i]));
  const layout = computeLayout(display.map((c) => c.parents.map((p) => index.get(p) ?? -1)));

  const labels = new Map<string, RefLabel[]>();
  const put = (sha: string, l: RefLabel): void => {
    const list = labels.get(sha) ?? [];
    list.push(l);
    labels.set(sha, list);
  };
  const refs: RefsInfo = { local: [], remotes: [], tags: [], stashes: [] };
  const locals = Object.keys(tips).sort((a, b) =>
    a === head ? -1 : b === head ? 1 : a.localeCompare(b),
  );
  const behindOrigin = (name: string): number => (name === head && head === "develop" ? 2 : 0);
  for (const name of locals) {
    const sha = tips[name];
    const hasRemote =
      name === "main" ||
      name === head ||
      openFeatures.slice(0, 1).includes(name) ||
      name === "feature/diff-split";
    const ahead = behindOrigin(name);
    refs.local.push({
      name,
      sha,
      isHead: name === head,
      upstream: hasRemote ? `origin/${name}` : null,
      ahead,
      behind: name === "main" && !opts.linear ? 0 : name === openFeatures[0] ? 3 : 0,
    });
    put(sha, label(name, "local", name === head));
    if (hasRemote) {
      const remoteSha = ahead > 0 ? firstParent(sha, ahead) : sha;
      refs.remotes.push({
        remote: "origin",
        name,
        fullName: `origin/${name}`,
        sha: remoteSha,
      });
      put(remoteSha, label(`origin/${name}`, "remote"));
    }
  }
  if (!opts.linear) {
    const sha = firstParent(tips.main, 3);
    refs.remotes.push({ remote: "upstream", name: "main", fullName: "upstream/main", sha });
    put(sha, label("upstream/main", "remote"));
  }
  for (const tag of tags) {
    refs.tags.push(tag);
    put(tag.sha, label(tag.name, "tag"));
  }
  if (stashSha) {
    refs.stashes.push({
      index: 0,
      message: "WIP on develop: experiment with lane colors",
      sha: stashSha,
    });
    put(stashSha, label("stash@{0}", "stash"));
  }
  const order = { local: 0, remote: 1, tag: 2, head: 0, stash: 3 } as const;
  for (const list of labels.values()) {
    list.sort(
      (a, b) =>
        Number(b.isCurrent) - Number(a.isCurrent) ||
        order[a.kind] - order[b.kind] ||
        a.name.localeCompare(b.name),
    );
  }

  const rows: CommitRow[] = display.map((c, i) => {
    const author = AUTHORS[c.author];
    return {
      sha: c.sha,
      shortSha: c.sha.slice(0, 7),
      summary: c.summary,
      authorName: author.name,
      authorEmail: author.email,
      authorTime: c.time,
      committerTime: c.time,
      parents: c.parents,
      isMerge: c.parents.length > 1,
      isStash: c.isStash ?? false,
      refs: labels.get(c.sha) ?? [],
      graph: layout.rows[i],
    };
  });
  return {
    path: opts.path,
    name: opts.name,
    head,
    headSha: tips[head],
    commits: display,
    rows,
    meta: { total: rows.length, maxColumns: layout.maxColumns, headSha: tips[head] },
    refs,
    bySha: index,
  };
}
