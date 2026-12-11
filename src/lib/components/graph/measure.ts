export interface Size {
  width: number;
  height: number;
}

/** Returns the freshly measured size, or `null` when it equals the previous one. */
export function changedSize(prev: Size, next: Size): Size | null {
  return prev.width === next.width && prev.height === next.height ? null : next;
}
