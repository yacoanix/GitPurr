export type Theme = "dark" | "light";

const STORAGE_KEY = "gitpurr.theme";

function isTheme(value: unknown): value is Theme {
  return value === "dark" || value === "light";
}

let current = $state<Theme>("dark");

export const theme = {
  get current(): Theme {
    return current;
  },
};

function apply(next: Theme): void {
  current = next;
  document.documentElement.dataset.theme = next;
}

export function initTheme(): void {
  const stored = localStorage.getItem(STORAGE_KEY);
  apply(isTheme(stored) ? stored : "dark");
}

export function toggleTheme(): void {
  const next: Theme = current === "dark" ? "light" : "dark";
  apply(next);
  localStorage.setItem(STORAGE_KEY, next);
}
