import type { FileChange, FileDiff } from "$lib/api/diff";
import type { WorkingStatus } from "$lib/api/status";
import { changeOf, makeDiff, mutate, sourceFor } from "./diffs";

/** One file of the mocked working tree in its three versions (null: absent there). */
interface WipFile {
  path: string;
  oldPath: string | null;
  head: string[] | null;
  index: string[] | null;
  work: string[] | null;
}

const same = (a: string[] | null, b: string[] | null): boolean =>
  a === b || (a !== null && b !== null && a.length === b.length && a.every((l, i) => l === b[i]));

/** Mutable working tree of the mocked repository: staging commands move content around. */
export class MockWip {
  private files: WipFile[];

  constructor(clean = false) {
    this.files = clean ? [] : buildFiles();
  }

  get hasChanges(): boolean {
    return this.files.some((f) => !same(f.head, f.index) || !same(f.index, f.work));
  }

  status(): WorkingStatus {
    const staged: FileChange[] = [];
    const unstaged: FileChange[] = [];
    for (const f of this.files) {
      if (!same(f.head, f.index)) staged.push(changeOf(this.diff(f.path, true)));
      if (!same(f.index, f.work)) unstaged.push(changeOf(this.diff(f.path, false)));
    }
    return {
      staged,
      unstaged,
      conflicted: [],
      untrackedCount: this.files.filter((f) => f.head === null && f.index === null && f.work)
        .length,
    };
  }

  diff(path: string, staged: boolean, context = 3): FileDiff {
    const f = this.files.find((x) => x.path === path);
    if (!f) return makeDiff(path, null, "modified", [], []);
    if (staged) {
      const status =
        f.head === null
          ? "added"
          : f.index === null
            ? "deleted"
            : f.oldPath
              ? "renamed"
              : "modified";
      return makeDiff(f.path, f.oldPath, status, f.head ?? [], f.index ?? [], context);
    }
    const status = f.index === null ? "added" : f.work === null ? "deleted" : "modified";
    return makeDiff(f.path, null, status, f.index ?? [], f.work ?? [], context);
  }

  stage(paths: string[]): void {
    for (const f of this.files) if (paths.includes(f.path)) f.index = f.work;
  }

  unstage(paths: string[]): void {
    for (const f of this.files) if (paths.includes(f.path)) f.index = f.head;
  }

  discard(paths: string[]): void {
    for (const f of this.files) if (paths.includes(f.path)) f.work = f.index;
  }

  /** Resets the tree to HEAD; untracked files go away only when asked. */
  discardAll(includeUntracked: boolean): void {
    const untracked = (f: WipFile): boolean => f.head === null && f.index === null;
    this.files = this.files.filter((f) => f.head !== null || (untracked(f) && !includeUntracked));
    for (const f of this.files) {
      if (untracked(f)) continue;
      f.index = f.head;
      f.work = f.head;
    }
  }

  stageAll(): void {
    this.stage(this.files.map((f) => f.path));
  }

  unstageAll(): void {
    this.unstage(this.files.map((f) => f.path));
  }
}

function buildFiles(): WipFile[] {
  const graphView = sourceFor("src/lib/components/graph/GraphView.svelte");
  const graphViewIndex = mutate(graphView, 11, 2);
  const store = sourceFor("src/lib/stores/graph.svelte.ts");
  const legacy = sourceFor("src/lib/util/legacy.ts");
  const format = sourceFor("src/lib/util/format.ts");
  const readme = sourceFor("README.md");
  const fresh = sourceFor("src/lib/components/staging/CommitTemplate.svelte");
  const api = sourceFor("src/lib/api/templates.ts");
  const css = sourceFor("src/lib/themes/lanes.css");
  return [
    // Staged and unstaged edits in the same file: the partial staging case.
    {
      path: "src/lib/components/graph/GraphView.svelte",
      oldPath: null,
      head: graphView,
      index: graphViewIndex,
      work: mutate(graphViewIndex, 12, 4),
    },
    {
      path: "src/lib/stores/graph.svelte.ts",
      oldPath: null,
      head: store,
      index: store,
      work: mutate(store, 13, 5),
    },
    {
      path: "src/lib/components/staging/CommitTemplate.svelte",
      oldPath: null,
      head: null,
      index: null,
      work: fresh,
    },
    { path: "src/lib/util/legacy.ts", oldPath: null, head: legacy, index: legacy, work: null },
    {
      path: "src/lib/themes/lanes.css",
      oldPath: null,
      head: css,
      index: css,
      work: mutate(css, 14, 2),
    },
    {
      path: "src/lib/util/dates.ts",
      oldPath: "src/lib/util/format.ts",
      head: format,
      index: mutate(format, 15, 2),
      work: mutate(format, 15, 2),
    },
    {
      path: "README.md",
      oldPath: null,
      head: readme,
      index: mutate(readme, 16, 2),
      work: mutate(readme, 16, 2),
    },
    { path: "src/lib/api/templates.ts", oldPath: null, head: null, index: api, work: api },
  ];
}
