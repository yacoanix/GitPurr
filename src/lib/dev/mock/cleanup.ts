import type {
  BranchToDelete,
  CleanupCandidate,
  CleanupList,
  CleanupStatus,
  DeleteResult,
} from "#lib/api/ops.ts";
import type { RefsInfo } from "#lib/api/repo.ts";

const DAY = 86400;

/** [name, status, commits outside the base, age in days, tip summary] */
const FIXTURES: [string, CleanupStatus, number, number, string][] = [
  ["fix/login-timeout", "merged", 0, 64, "fix: retry the token refresh once"],
  ["experiment/webgl-renderer", "gone", 7, 41, "wip: instanced lane drawing"],
  ["feature/stash-preview", "gone", 3, 12, "feat: show stashed files before applying"],
  ["chore/bump-dependencies", "merged", 0, 5, "chore(deps): bump vite and svelte"],
  ["feature/tag-signing", "merged", 0, 2, "feat: sign annotated tags when configured"],
];

/** Deleting this one fails, so the result view shows a failure. */
const STUCK = "chore/bump-dependencies";

const deleted = new Set<string>();

const fakeSha = (name: string): string => {
  let h = 2166136261;
  let out = "";
  while (out.length < 40) {
    for (const c of name) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
    out += (h >>> 0).toString(16).padStart(8, "0");
  }
  return out.slice(0, 40);
};

/** `upstream/*` bases have nothing to clean up, which shows the empty state. */
export function mockCleanupList(refs: RefsInfo, base: string | null): CleanupList {
  const now = Math.floor(Date.now() / 1000);
  const chosen = base ?? "main";
  const candidates: CleanupCandidate[] = chosen.startsWith("upstream/")
    ? []
    : FIXTURES.filter(([name]) => !deleted.has(name)).map(
        ([name, status, unmerged, age, summary]) => ({
          name,
          sha: fakeSha(name),
          lastCommitTime: now - age * DAY,
          summary,
          status,
          unmerged,
        }),
      );
  return {
    base: chosen,
    bases: [...refs.local.map((b) => b.name), ...refs.remotes.map((r) => r.fullName)],
    candidates,
  };
}

export function mockDeleteBranches(branches: BranchToDelete[]): DeleteResult[] {
  return branches.map(({ name, sha }) => {
    if (name === STUCK) return { name, sha, failure: { kind: "moved" } };
    deleted.add(name);
    return { name, sha, failure: null };
  });
}
