import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import Markdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { Diagram } from './Page';
import { openUrl } from '@tauri-apps/plugin-opener';
import { Code2, MessageCircleQuestion, MoreHorizontal, SearchCheck, Telescope, type LucideIcon } from 'lucide-react';
import type { Kind } from '../lib/types';
import { modeName } from '../lib/format';
import { looksLikeShell } from '../lib/highlight';
import { Code } from './Code';
import { Hint, type Tone } from './marks';

export const openLink = (url: string) => void openUrl(url).catch(() => {});

export const Md = React.memo(function Md({ text }: { text: string }) {
  return (
    <div className="md">
      <Markdown
        remarkPlugins={[remarkGfm]}
        components={{
          a: ({ href, children }) => (
            <a
              href={href}
              onClick={(e) => {
                e.preventDefault();
                if (href && /^https?:/.test(href)) openLink(href);
              }}
            >
              {children}
            </a>
          ),
          pre: ({ children }) => {
            const code = React.isValidElement<{ className?: string; children?: React.ReactNode }>(children) ? children.props : {};
            const text = String(code.children ?? '').replace(/\n$/, '');
            const language = /language-(\S+)/.exec(code.className ?? '')?.[1] ?? (looksLikeShell(text) ? 'bash' : undefined);
            const shown = (
              <pre>
                <code>
                  <Code text={text} language={language} />
                </code>
              </pre>
            );
            return language === 'mermaid' ? <Diagram text={text}>{shown}</Diagram> : shown;
          },
          // Remote images would let model output call out to other servers.
          img: ({ alt }) => <em>[image: {alt || 'no description'}]</em>,
        }}
      >
        {text}
      </Markdown>
    </div>
  );
});

export const MODE_ICONS = { code: Code2, review: SearchCheck, ask: MessageCircleQuestion, research: Telescope };

/** The kind of task, as a small colored tile or a bare icon. */
export function ModeIcon({ mode, bare }: { mode: Kind; bare?: boolean }) {
  const Icon = MODE_ICONS[mode];
  return bare ? <Icon size={13} aria-hidden /> : (
    <span className={`tile ${mode}`} role="img" aria-label={modeName[mode]} title={modeName[mode]}>
      <Icon size={15} aria-hidden />
    </span>
  );
}

export { StatusTag } from './marks';

export function Toggle({
  on,
  onChange,
  label,
  disabled,
}: {
  on: boolean;
  onChange: (on: boolean) => void;
  label: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      disabled={disabled}
      className={`toggle ${on ? '' : 'off'}`}
      onClick={() => onChange(!on)}
    />
  );
}

export const Tile = ({ icon: Icon, tone = '' }: { icon: LucideIcon; tone?: Tone }) => (
  <span className={`tile tone-${tone || 'plain'}`} aria-hidden>
    <Icon size={15} />
  </span>
);

export function Setting({
  icon,
  tone = '',
  title,
  help,
  more,
  children,
}: {
  /** An icon gets a tile in `tone`. Anything else is shown as it is. */
  icon?: LucideIcon | React.ReactElement;
  tone?: Tone;
  title: string;
  /** Always shown, so a few words at most. */
  help?: React.ReactNode;
  /** The whole story, behind a question mark. */
  more?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <div data-setting={title} className="setting">
      {React.isValidElement(icon) ? icon : icon ? <Tile icon={icon as LucideIcon} tone={tone} /> : null}
      <div className="setting-text">
        <div className="setting-title">
          {title}
          {more && <Hint about={title}>{more}</Hint>}
        </div>
        {help && <div className="setting-help">{help}</div>}
      </div>
      <div className="setting-control">{children}</div>
    </div>
  );
}

/** Text field that saves when you leave it or press Enter. */
export function SavedInput({
  value,
  onSave,
  long,
  ...rest
}: { value: string; onSave: (v: string) => void; /** Several lines. */ long?: boolean } & Omit<
  React.InputHTMLAttributes<HTMLInputElement>,
  'value' | 'onChange' | 'onBlur'
>) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  if (long) {
    return (
      <textarea
        aria-label={rest['aria-label']}
        placeholder={rest.placeholder}
        className={`field ${rest.className ?? ''}`}
        rows={3}
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={() => draft !== value && onSave(draft)}
      />
    );
  }
  return (
    <input
      {...rest}
      className={`field ${rest.className ?? ''}`}
      value={draft}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => draft !== value && onSave(draft)}
      onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
    />
  );
}

export interface MenuItem {
  label: string;
  icon?: React.ReactNode;
  danger?: boolean;
  /** Ask once more, in place, before running. */
  confirm?: string;
  run: () => void;
}

export function Menu({ items, label = 'More actions' }: { items: MenuItem[]; label?: string }) {
  const [open, setOpen] = useState(false);
  const [armed, setArmed] = useState<string | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) {
      setArmed(null);
      return;
    }
    const away = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && setOpen(false);
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false);
    window.addEventListener('mousedown', away);
    window.addEventListener('keydown', esc);
    return () => {
      window.removeEventListener('mousedown', away);
      window.removeEventListener('keydown', esc);
    };
  }, [open]);
  return (
    <div className="menu-wrap" ref={ref}>
      <button className="btn icon" aria-label={label} aria-expanded={open} onClick={() => setOpen(!open)}>
        <MoreHorizontal size={15} />
      </button>
      {open && (
        <div className="menu" role="menu">
          {items.map((i) => (
            <button
              key={i.label}
              role="menuitem"
              className={i.danger ? 'danger' : ''}
              onClick={() => {
                if (i.confirm && armed !== i.label) {
                  setArmed(i.label);
                  return;
                }
                setOpen(false);
                i.run();
              }}
            >
              {i.icon}
              {armed === i.label ? i.confirm : i.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

export function Empty({ icon, title, children }: { icon?: React.ReactNode; title: string; children?: React.ReactNode }) {
  return (
    <div className="empty">
      {icon && <div className="empty-icon">{icon}</div>}
      <div className="empty-title">{title}</div>
      {children}
    </div>
  );
}

/** Whether the system asks for less motion. */
export const still = () => window.matchMedia('(prefers-reduced-motion: reduce)').matches;

/** Folds its content open and closed. The content stays until the fold has finished. */
export function Reveal({ open, children }: { open: boolean; children: React.ReactNode }) {
  const [state, setState] = useState<'open' | 'opening' | 'closing' | 'closed'>(open ? 'open' : 'closed');
  const was = useRef(open);
  const last = useRef(children);
  if (open) last.current = children;
  if (was.current !== open) {
    was.current = open;
    setState(still() ? (open ? 'open' : 'closed') : open ? 'opening' : 'closing');
  }
  // Timed instead of waiting for the animation to end, which never happens if it is cancelled.
  useEffect(() => {
    if (state !== 'opening' && state !== 'closing') return;
    const done = window.setTimeout(() => setState(state === 'opening' ? 'open' : 'closed'), state === 'opening' ? 270 : 180);
    return () => window.clearTimeout(done);
  }, [state]);
  if (state === 'closed' && !open) return null;
  return (
    <div className={`reveal ${state}`} inert={!open}>
      <div>{last.current}</div>
    </div>
  );
}

/** Plays an exit, then runs `then`. Puts the elements back if they are still there afterwards. */
export async function leave(els: HTMLElement[], then: () => unknown) {
  const moves = still()
    ? []
    : els.map((el, i) => {
        el.classList.add('leaving');
        el.style.overflow = 'hidden';
        const height = `${el.offsetHeight}px`;
        return el.animate(
          [
            { height, opacity: 1 },
            { height, opacity: 0, transform: 'translateX(14px)', offset: 0.55 },
            { height: '0px', opacity: 0, transform: 'translateX(14px)' },
          ],
          { duration: 320, delay: 90 + Math.min(i, 8) * 35, easing: 'cubic-bezier(0.22, 1, 0.36, 1)', fill: 'forwards' },
        );
      });
  // A hidden window pauses animations, which must not hold up the change itself.
  await Promise.race([Promise.allSettled(moves.map((m) => m.finished)), new Promise((r) => setTimeout(r, 900))]);
  await then();
  // Let the list redraw without them first.
  await new Promise((r) => setTimeout(r, 60));
  moves.forEach((m) => m.cancel());
  els.forEach((el) => {
    el.classList.remove('leaving');
    el.style.overflow = '';
  });
}

/** Moves one marker between the selected items of a tab bar, menu or segmented control. */
export function useMarker<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const place = () => {
    const box = ref.current;
    const on = box?.querySelector<HTMLElement>('[aria-selected="true"], [aria-checked="true"], [aria-current="page"]');
    box?.style.setProperty('--on', on ? '1' : '0');
    if (!box || !on) return;
    box.style.setProperty('--x', `${on.offsetLeft}px`);
    box.style.setProperty('--y', `${on.offsetTop}px`);
    box.style.setProperty('--w', `${on.offsetWidth}px`);
  };
  useLayoutEffect(place);
  useEffect(() => {
    const box = ref.current;
    if (!box) return;
    const watch = new ResizeObserver(place);
    [box, ...box.children].forEach((el) => watch.observe(el));
    return () => watch.disconnect();
  }, []);
  return ref;
}

/** Arrow keys for a group of radio buttons, as the system's own have. Goes on the group. */
export function radioKeys(e: React.KeyboardEvent<HTMLElement>) {
  const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
  if (!step) return;
  e.preventDefault();
  const all = [...e.currentTarget.querySelectorAll<HTMLElement>('[role="radio"]')];
  const next = all[(all.indexOf(document.activeElement as HTMLElement) + step + all.length) % all.length];
  next.focus();
  next.click();
}

/** Only the chosen radio button is a tab stop. */
export const radio = (on: boolean) => ({ role: 'radio', 'aria-checked': on, tabIndex: on ? 0 : -1 });

/** Time since `from`, ticking while shown. */
export function Elapsed({ from }: { from: number }) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(t);
  }, []);
  const s = Math.max(0, Math.floor((now - from) / 1000));
  const m = Math.floor(s / 60);
  return <>{m >= 60 ? `${Math.floor(m / 60)}h ${m % 60}m` : m > 0 ? `${m}m ${s % 60}s` : `${s}s`}</>;
}
