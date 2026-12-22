import { canDrop, dropKey, targetOf, type DragSource } from "#lib/components/graph/dnd.ts";

/** Pointer movement before a press turns into a drag. */
export const DRAG_THRESHOLD_PX = 5;

interface DragState {
  active: boolean;
  source: DragSource | null;
  x: number;
  y: number;
  /** `dropKey` of the branch under the pointer, when it accepts the drop. */
  over: string | null;
}

/** Live drag & drop state (ghost position and highlighted target). */
export const drag: DragState = $state({ active: false, source: null, x: 0, y: 0, over: null });

let swallowClick = false;

/** True once after a drag ended: the click that follows `pointerup` must be ignored. */
export function consumeDragClick(): boolean {
  const value = swallowClick;
  swallowClick = false;
  return value;
}

function targetAt(x: number, y: number, source: DragSource): string | null {
  const name = targetOf(document.elementFromPoint(x, y));
  return name !== null && canDrop(source, name) ? name : null;
}

/**
 * Starts tracking a press on a branch element with pointer events (HTML5 DnD is
 * unreliable in WebView2 / WebKitGTK). `ondrop` runs when released over a target.
 */
export function beginDrag(
  event: PointerEvent,
  source: DragSource,
  ondrop: (target: string, x: number, y: number) => void,
): void {
  if (event.button !== 0 || drag.active) return;
  const startX = event.clientX;
  const startY = event.clientY;
  let started = false;

  const finish = (): void => {
    window.removeEventListener("pointermove", move, true);
    window.removeEventListener("pointerup", up, true);
    window.removeEventListener("pointercancel", cancel, true);
    window.removeEventListener("keydown", key, true);
    document.body.classList.remove("dragging-branch");
    drag.active = false;
    drag.source = null;
    drag.over = null;
  };

  function move(e: PointerEvent): void {
    if (!started) {
      if (Math.hypot(e.clientX - startX, e.clientY - startY) < DRAG_THRESHOLD_PX) return;
      started = true;
      drag.active = true;
      drag.source = source;
      document.body.classList.add("dragging-branch");
    }
    drag.x = e.clientX;
    drag.y = e.clientY;
    const target = targetAt(e.clientX, e.clientY, source);
    drag.over = target === null ? null : dropKey(target);
  }

  function up(e: PointerEvent): void {
    const target = started ? targetAt(e.clientX, e.clientY, source) : null;
    finish();
    if (started) {
      swallowClick = true;
      setTimeout(() => (swallowClick = false), 60);
    }
    if (target !== null) ondrop(target, e.clientX, e.clientY);
  }

  function cancel(): void {
    finish();
  }

  function key(e: KeyboardEvent): void {
    if (e.key === "Escape") {
      e.stopPropagation();
      finish();
      swallowClick = started;
      setTimeout(() => (swallowClick = false), 60);
    }
  }

  window.addEventListener("pointermove", move, true);
  window.addEventListener("pointerup", up, true);
  window.addEventListener("pointercancel", cancel, true);
  window.addEventListener("keydown", key, true);
}
