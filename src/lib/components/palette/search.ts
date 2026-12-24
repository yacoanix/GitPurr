/** Filters, ranks, groups and caps the palette items for a query. */
import { TIER, fuzzyMatch } from "./fuzzy.ts";
import type { PaletteGroup, PaletteItem } from "./items.ts";

export const MAX_PER_GROUP = 20;
export const MAX_RESULTS = 60;

export interface PaletteRow {
  item: PaletteItem;
  indices: number[];
  /** Position in the flat list the keyboard walks. */
  index: number;
}

export interface PaletteSection {
  group: PaletteGroup;
  rows: PaletteRow[];
}

export interface PaletteResults {
  sections: PaletteSection[];
  /** The same rows in display order. */
  rows: PaletteRow[];
  /** Matches left out by the caps. */
  hidden: number;
}

interface Scored {
  item: PaletteItem;
  indices: number[];
  score: number;
  recency: number;
}

const GROUP_ORDER: readonly PaletteGroup[] = [
  "recent",
  "actions",
  "branches",
  "tags",
  "repos",
  "settings",
];

function number(grouped: [PaletteGroup, Scored[]][], hidden: number): PaletteResults {
  const rows: PaletteRow[] = [];
  const sections = grouped.map(([group, list]) => ({
    group,
    rows: list.map(({ item, indices }) => {
      const row = { item, indices, index: rows.length };
      rows.push(row);
      return row;
    }),
  }));
  return { sections, rows, hidden };
}

/** With no query: recently used commands, then the actions. */
function initial(items: readonly PaletteItem[], recent: readonly string[]): PaletteResults {
  const byId = new Map(items.map((item) => [item.id, item]));
  const used = recent.flatMap((id) => byId.get(id) ?? []);
  const taken = new Set(used.map((item) => item.id));
  const actions = items.filter((item) => item.group === "actions" && !taken.has(item.id));
  const plain = (item: PaletteItem): Scored => ({ item, indices: [], score: 0, recency: 0 });
  const grouped: [PaletteGroup, Scored[]][] = [];
  if (used.length > 0) grouped.push(["recent", used.map(plain)]);
  const room = MAX_RESULTS - used.length;
  if (actions.length > 0) grouped.push(["actions", actions.slice(0, room).map(plain)]);
  return number(grouped, Math.max(0, actions.length - room));
}

export function searchItems(
  items: readonly PaletteItem[],
  query: string,
  recent: readonly string[] = [],
): PaletteResults {
  if (!query.trim()) return initial(items, recent);
  const groups = new Map<PaletteGroup, Scored[]>();
  let total = 0;
  for (const item of items) {
    let match = fuzzyMatch(query, item.label);
    if (item.keywords) {
      // A keyword-only hit ranks one tier below the same hit on the label.
      const extra = fuzzyMatch(query, item.keywords);
      if (extra && (!match || extra.score - TIER > match.score)) {
        match = { score: extra.score - TIER, indices: match?.indices ?? [] };
      }
    }
    if (!match) continue;
    total++;
    const at = recent.indexOf(item.id);
    const scored = { item, ...match, recency: at < 0 ? recent.length : at };
    const list = groups.get(item.group);
    if (list) list.push(scored);
    else groups.set(item.group, [scored]);
  }
  for (const list of groups.values()) {
    list.sort((a, b) => b.score - a.score || a.recency - b.recency);
  }
  const ordered = [...groups.entries()].sort(
    (a, b) =>
      b[1][0].score - a[1][0].score || GROUP_ORDER.indexOf(a[0]) - GROUP_ORDER.indexOf(b[0]),
  );
  let room = MAX_RESULTS;
  const capped: [PaletteGroup, Scored[]][] = [];
  for (const [group, list] of ordered) {
    const kept = list.slice(0, Math.min(MAX_PER_GROUP, room));
    room -= kept.length;
    if (kept.length > 0) capped.push([group, kept]);
  }
  return number(capped, total - (MAX_RESULTS - room));
}

/** Next row for a navigation key, wrapping around; `null` for other keys. */
export function moveActive(key: string, current: number, count: number): number | null {
  if (count === 0) return null;
  if (key === "ArrowDown") return (current + 1) % count;
  if (key === "ArrowUp") return (current - 1 + count) % count;
  if (key === "Home") return 0;
  if (key === "End") return count - 1;
  return null;
}
