/**
 * Returns the entry of `key`, creating it with `make` on first use.
 *
 * Svelte does not subscribe a derived or effect to `$state` created while it runs (it would
 * invalidate itself). A per-repository store first requested from inside a `$derived` (e.g.
 * the main area asking whether a diff is open) would therefore never notify that derived.
 * Creating the entry in its own root effect keeps its state out of the caller's run, so the
 * caller tracks it normally. The root is never disposed: entries live until pruned.
 */
export function getOrCreate<T>(map: Map<string, T>, key: string, make: () => T): T {
  const existing = map.get(key);
  if (existing !== undefined) return existing;
  let created: T | undefined;
  $effect.root(() => {
    created = make();
  });
  // The server build of Svelte (used by unit tests) does not run the root.
  created ??= make();
  map.set(key, created);
  return created;
}
