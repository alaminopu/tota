import { getCurrentWindow } from '@tauri-apps/api/window';

export type Theme = 'system' | 'light' | 'dark';
const KEY = 'tota:theme';
const dark = () => window.matchMedia('(prefers-color-scheme: dark)');

export function theme(): Theme {
  const saved = localStorage.getItem(KEY);
  return saved === 'light' || saved === 'dark' ? saved : 'system';
}

function paint() {
  const now = theme();
  document.documentElement.dataset.theme = now === 'system' ? (dark().matches ? 'dark' : 'light') : now;
}

/** The window's own parts, such as its menus, follow too. */
const native = () => void Promise.resolve().then(() => getCurrentWindow().setTheme(theme() === 'system' ? null : (theme() as 'light' | 'dark'))).catch(() => {});

export function setTheme(next: Theme) {
  localStorage.setItem(KEY, next);
  paint();
  native();
}

/** Before anything is drawn. */
export function startTheme() {
  paint();
  native();
  dark().addEventListener('change', paint);
}
