/** Deterministic pseudo random numbers so every run of the harness draws the same repository. */
export function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** A 40 character hex id derived from `seed` and `n` (stable and unique enough for fixtures). */
export function fakeSha(seed: number, n: number): string {
  const rand = mulberry32((Math.imul(seed, 2654435761) + Math.imul(n, 40503)) >>> 0);
  let out = "";
  for (let i = 0; i < 5; i++)
    out += Math.floor(rand() * 0xffffffff)
      .toString(16)
      .padStart(8, "0");
  return out.slice(0, 40);
}

export function pick<T>(rand: () => number, items: readonly T[]): T {
  return items[Math.floor(rand() * items.length)];
}
