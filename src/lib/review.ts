/** What a key does while going through what waits. `on` says whether something is picked: only then can a key answer anything. */
export type Move = 'next' | 'back' | 'yes' | 'no' | 'open' | 'end' | { choice: number };

export function moveFor(e: Pick<KeyboardEvent, 'key' | 'metaKey' | 'ctrlKey' | 'altKey' | 'repeat'>, on: boolean): Move | null {
  if (e.metaKey || e.ctrlKey || e.altKey) return null;
  const k = e.key.toLowerCase();
  if (k === 'j') return 'next';
  // Someone who types without looking must not approve a thing, so nothing else works before something is picked.
  if (!on) return null;
  if (k === 'k') return 'back';
  if (k === 'escape') return 'end';
  // A key held down would go on to the next one.
  if (e.repeat) return null;
  if (k === 'a') return 'yes';
  if (k === 'd') return 'no';
  if (k === 'o') return 'open';
  return /^[1-9]$/.test(k) ? { choice: Number(k) } : null;
}

/** Which one is picked after a step. It stays at the ends. */
export function step(ids: string[], at: string | null, by: 1 | -1) {
  if (!ids.length) return null;
  const i = at ? ids.indexOf(at) : -1;
  return i < 0 ? ids[0] : ids[Math.max(0, Math.min(ids.length - 1, i + by))];
}

/** What is picked once `at` is dealt with: the one that took its place, or the last. */
export const stay = (ids: string[], at: string, was: number) => (ids.includes(at) ? at : (ids[Math.min(Math.max(was, 0), ids.length - 1)] ?? null));

/** How long something has to be on screen before a key can answer it. */
export const SETTLE_MS = 600;
