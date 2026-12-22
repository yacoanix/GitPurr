import type { FileChange, FileDiff } from "#lib/api/diff.ts";
import type { WorkingStatus } from "#lib/api/status.ts";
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

  /** Drops everything but the new untracked files (idempotent). */
  keepOnlyUntracked(): void {
    this.files = this.files.filter((f) => f.head === null && f.index === null);
  }

  /** Adds the Windows-1252 file (first in the list) unless it is already there. */
  addEncodingFixture(): void {
    if (this.files.some((f) => f.path === LATIN1_PATH)) return;
    this.files.unshift({
      path: LATIN1_PATH,
      oldPath: null,
      head: LATIN1_HEAD,
      index: LATIN1_HEAD,
      work: LATIN1_WORK,
    });
  }

  /** `encoding` is the mode the frontend asked the file to be decoded with. */
  diff(path: string, staged: boolean, context = 3, encoding = "auto"): FileDiff {
    const f = this.files.find((x) => x.path === path);
    if (!f) return makeDiff(path, null, "modified", [], []);
    const dec = (lines: string[] | null): string[] =>
      (f.path === LATIN1_PATH ? decodeLatin1(lines, encoding) : lines) ?? [];
    if (staged) {
      const status =
        f.head === null
          ? "added"
          : f.index === null
            ? "deleted"
            : f.oldPath
              ? "renamed"
              : "modified";
      return makeDiff(f.path, f.oldPath, status, dec(f.head), dec(f.index), context);
    }
    const status = f.index === null ? "added" : f.work === null ? "deleted" : "modified";
    return makeDiff(f.path, null, status, dec(f.index), dec(f.work), context);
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

/** Windows-1252 file of the mocked working tree (added with `?enc=1`). */
const LATIN1_PATH = "docs/notas-windows-1252.txt";

const LATIN1_HEAD = [
  "Notas de configuración",
  "",
  "Última revisión: diciembre",
  "Señal de salida: canción, niño, café",
  "Precio de la licencia: 5 € al año",
  "Contacto: Ángel Muñoz <angel@example.dev>",
];
const LATIN1_WORK = [
  "Notas de configuración",
  "",
  "Última revisión: enero, información actualizada",
  "Señal de salida: canción, niño, café y té",
  "Precio de la licencia: 5 € al año",
  "Contacto: Ángel Muñoz <angel@example.dev>",
  "Está prohibido el uso sin autorización.",
];

/** What the file written in Windows-1252 looks like when decoded with `mode`. */
function decodeLatin1(lines: string[] | null, mode: string): string[] | null {
  if (!lines) return lines;
  const readable = ["auto", "windows-1252", "iso-8859-1", "iso-8859-15"].includes(mode);
  return readable ? lines : lines.map((l) => l.replace(/[\u0080-￿]/g, "�"));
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
