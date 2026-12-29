import React, { createContext, useContext, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Keyboard, X } from 'lucide-react';
import type { Run } from '../lib/types';
import { moveFor, SETTLE_MS, stay, step } from '../lib/review';
import { Act } from './marks';
import { still } from './ui';

/** The task picked while going through what waits. */
const Picked = createContext<string | null>(null);
export const PickedOne = Picked.Provider;
export const usePicked = (id: string) => useContext(Picked) === id;

const TYPING = 'input:not([type=checkbox]), textarea, select, [contenteditable]';
const list = (box: HTMLElement | null) => [...(box?.querySelectorAll<HTMLElement>('[data-need]') ?? [])];
const idOf = (el: HTMLElement) => el.dataset.need!;
/** The first thing to answer in a row, unless it is folding away. */
const card = (row?: HTMLElement) => row?.querySelector<HTMLElement>('.reveal:not([inert]) .need-body > .gate');

/** Goes through everything that waits in `box`, one after the other, by keyboard. */
export function useReview(box: React.RefObject<HTMLElement | null>, runs: Run[], onOpen: (id: string) => void) {
  const [at, setAt] = useState<string | null>(null);
  const place = useRef(0);
  const since = useRef(0);
  const run = runs.find((r) => r.id === at);
  /** Changes with what is asked, so that a new question can't get the answer to the last one. */
  const asked = run ? [run.id, run.status, ...run.gates.map((g) => g.id), ...(run.proposals ?? []).map((p) => `${p.id}${p.state}${p.body}`)].join() : at;

  useLayoutEffect(() => {
    if (!at) return;
    const ids = list(box.current).map(idOf);
    const next = stay(ids, at, place.current);
    if (next) place.current = ids.indexOf(next);
    if (next !== at) setAt(next);
  });
  useEffect(() => {
    since.current = Date.now();
    if (!at) return;
    const show = () => list(box.current).find((el) => idOf(el) === at)?.scrollIntoView({ block: 'nearest', behavior: still() ? 'auto' : 'smooth' });
    show();
    // Again once it has unfolded.
    const later = window.setTimeout(show, 300);
    return () => window.clearTimeout(later);
  }, [asked]);

  const latest = useRef<(e: KeyboardEvent) => void>(() => {});
  latest.current = (e) => {
    if (e.defaultPrevented || document.querySelector('dialog[open], [role=menu], [role=listbox]')) return;
    const on = e.target as HTMLElement;
    if (on.closest?.(TYPING)) {
      if (e.key === 'Escape' && at && box.current?.contains(on)) on.blur();
      return;
    }
    const move = moveFor(e, !!at);
    if (!move) return;
    e.preventDefault();
    const rows = list(box.current);
    if (move === 'next' || move === 'back') return setAt(step(rows.map(idOf), at, move === 'next' ? 1 : -1));
    if (move === 'end') return setAt(null);
    if (move === 'open') return onOpen(at!);
    if (Date.now() - since.current < SETTLE_MS) return;
    const here = card(rows.find((el) => idOf(el) === at));
    const key = typeof move === 'object' ? String(move.choice) : move;
    const button = here?.querySelector<HTMLButtonElement>(`[data-answer="${key}"]`);
    if (button && !button.disabled) button.click();
    // It needs a word from the user first.
    else if (move === 'no' || (move === 'yes' && !button)) here?.querySelector<HTMLElement>('input.field, textarea.field')?.focus();
  };
  useEffect(() => {
    const key = (e: KeyboardEvent) => latest.current(e);
    // Writing a new task is something else.
    const focus = (e: FocusEvent) => {
      const el = e.target as HTMLElement;
      if (el.closest?.(TYPING) && !box.current?.contains(el)) setAt(null);
    };
    window.addEventListener('keydown', key);
    window.addEventListener('focusin', focus);
    return () => {
      window.removeEventListener('keydown', key);
      window.removeEventListener('focusin', focus);
    };
  }, []);
  return { at, begin: () => setAt(step(list(box.current).map(idOf), null, 1)), end: () => setAt(null) };
}
export type Review = ReturnType<typeof useReview>;

const KEYS = [['J', 'K', 'Next, back'], ['A', 'Yes'], ['D', 'No'], ['O', 'Open']];

/** Starts going through the list, and shows the keys meanwhile. */
export function ReviewKeys({ review }: { review: Review }) {
  if (!review.at)
    return (
      <button className="btn small review-start" title="One after the other, by keyboard" onClick={(e) => { e.currentTarget.blur(); review.begin(); }}>
        <Keyboard size={13} className="ink-violet" />
        Go through them
        <kbd>J</kbd>
      </button>
    );
  return (
    <span className="review-keys" role="status">
      {KEYS.map((k) => (
        <span key={k[0]}>
          {k.slice(0, -1).map((c) => <kbd key={c}>{c}</kbd>)}
          {k[k.length - 1]}
        </span>
      ))}
      <Act icon={X} name="Stop (Esc)" onClick={review.end} />
    </span>
  );
}
