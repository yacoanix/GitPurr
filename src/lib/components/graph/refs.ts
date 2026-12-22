import type { RefLabel } from "#lib/api/graph.ts";

/** One pill in the ref column; a local branch and its remote share a pill. */
export interface RefPill {
  key: string;
  label: string;
  local: boolean;
  /** Remote prefix (e.g. "origin") when a remote branch is part of the pill. */
  remote: string | null;
  tag: boolean;
  stash: boolean;
  head: boolean;
  current: boolean;
  /** Local branch name when the pill stands for one. */
  localName: string | null;
  /** Full remote branch name (`origin/main`) when the pill includes one. */
  remoteRef: string | null;
  /** Tag name for tag pills. */
  tagName: string | null;
  /** Full text for tooltips. */
  title: string;
}

/** Where a branch pill lives: only here, only on the remote, or both at this commit. */
export type PillState = "local" | "remote" | "sync" | null;

/** Sync state of a pill (null for tags, stashes and HEAD). */
export function pillState(pill: RefPill): PillState {
  if (pill.local && pill.remote) return "sync";
  if (pill.local) return "local";
  if (pill.remote) return "remote";
  return null;
}

/** Merges `main` + `origin/main` into one pill and keeps the rest as is. */
export function groupRefs(refs: RefLabel[]): RefPill[] {
  const pills: RefPill[] = [];
  const locals = new Map<string, RefPill>();
  for (const ref of refs) {
    if (ref.kind === "local") {
      const pill: RefPill = {
        key: `l:${ref.name}`,
        label: ref.name,
        local: true,
        remote: null,
        tag: false,
        stash: false,
        head: false,
        current: ref.isCurrent,
        localName: ref.name,
        remoteRef: null,
        tagName: null,
        title: ref.name,
      };
      locals.set(ref.name, pill);
      pills.push(pill);
    }
  }
  for (const ref of refs) {
    if (ref.kind === "local") continue;
    if (ref.kind === "remote") {
      const slash = ref.name.indexOf("/");
      const remote = slash > 0 ? ref.name.slice(0, slash) : ref.name;
      const branch = slash > 0 ? ref.name.slice(slash + 1) : ref.name;
      const local = locals.get(branch);
      if (local && local.remote === null) {
        local.remote = remote;
        local.remoteRef = ref.name;
        local.title = `${local.title} · ${ref.name}`;
        continue;
      }
      pills.push({
        key: `r:${ref.name}`,
        label: ref.name,
        local: false,
        remote,
        tag: false,
        stash: false,
        head: false,
        current: false,
        localName: null,
        remoteRef: ref.name,
        tagName: null,
        title: ref.name,
      });
      continue;
    }
    pills.push({
      key: `${ref.kind}:${ref.name}`,
      label: ref.name,
      local: false,
      remote: null,
      tag: ref.kind === "tag",
      stash: ref.kind === "stash",
      head: ref.kind === "head",
      current: ref.isCurrent,
      localName: null,
      remoteRef: null,
      tagName: ref.kind === "tag" ? ref.name : null,
      title: ref.name,
    });
  }
  // The current branch always comes first.
  pills.sort((a, b) => Number(b.current) - Number(a.current));
  return pills;
}

const CHAR_WIDTH = 6.6;
const PILL_CHROME = 40;
const ICON_WIDTH = 18;
const GAP = 4;
const CHIP_WIDTH = 34;

/** Estimated rendered width of a pill; `extra` is room for additions such as a PR badge. */
export function pillWidth(pill: RefPill, extra = 0): number {
  // PILL_CHROME covers one icon; a merged local+remote pill shows two.
  const icons = pill.local && pill.remote ? 1 : 0;
  return pill.label.length * CHAR_WIDTH + PILL_CHROME + icons * ICON_WIDTH + extra;
}

/** Estimated width of the `PR #n` badge of a pill (text, padding and margin). */
export function prBadgeWidth(number: number): number {
  return `PR #${number}`.length * 6 + 18;
}

/**
 * Picks how many pills fit in `width` px. When some do not fit, room for a
 * "+N" chip is reserved. At least one pill is always shown.
 */
export function fitPills(
  pills: RefPill[],
  width: number,
  extra: (pill: RefPill) => number = () => 0,
): { shown: RefPill[]; hidden: RefPill[] } {
  const total = pills.reduce((sum, p) => sum + pillWidth(p, extra(p)) + GAP, 0);
  if (total <= width) return { shown: pills, hidden: [] };
  const shown: RefPill[] = [];
  let used = CHIP_WIDTH;
  for (const pill of pills) {
    const w = pillWidth(pill, extra(pill)) + GAP;
    if (shown.length > 0 && used + w > width) break;
    shown.push(pill);
    used += w;
  }
  return { shown, hidden: pills.slice(shown.length) };
}
