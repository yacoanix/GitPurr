import type { MenuItem } from "#lib/components/common/menu.ts";

export interface OpenMenu {
  x: number;
  y: number;
  items: MenuItem[];
  onselect: (id: string) => void;
}

interface MenuState {
  current: OpenMenu | null;
}

/** The single context menu currently on screen (rendered by `ContextMenuHost`). */
export const menuState: MenuState = $state({ current: null });

/** Opens a menu at viewport coordinates; empty menus are ignored. */
export function openMenu(
  x: number,
  y: number,
  items: MenuItem[],
  onselect: (id: string) => void,
): void {
  if (items.length === 0) return;
  menuState.current = { x, y, items, onselect };
}

export function closeMenu(): void {
  menuState.current = null;
}

/** Opens a menu at the pointer of a `contextmenu` event, suppressing the native one. */
export function openMenuAt(
  event: MouseEvent,
  items: MenuItem[],
  onselect: (id: string) => void,
): void {
  event.preventDefault();
  event.stopPropagation();
  openMenu(event.clientX, event.clientY, items, onselect);
}
