import React, { useEffect, useRef, useState } from 'react';
import { Folder, GitBranch, RotateCcw } from 'lucide-react';
import { listen } from '@tauri-apps/api/event';
import { FitAddon } from '@xterm/addon-fit';
import { WebLinksAddon } from '@xterm/addon-web-links';
import { Terminal as Screen, type ITheme } from '@xterm/xterm';
import '@xterm/xterm/css/xterm.css';
import { api } from '../lib/api';
import { baseName } from '../lib/format';
import type { Run, TermPiece } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { openLink } from './ui';

/** The app's own colors, so that it reads as part of the page in light and dark. */
function colors(): ITheme {
  const css = getComputedStyle(document.documentElement);
  const v = (name: string) => css.getPropertyValue(`--${name}`).trim();
  const dark = document.documentElement.dataset.theme === 'dark';
  const all = dark
    ? { black: '#3a3833', red: '#f08a7b', green: '#6fcb9f', yellow: '#e6b450', blue: '#7ba6fb', magenta: '#c39bf5', cyan: '#64c7cf', white: '#d8d5cc', brightBlack: '#8b877c', brightWhite: '#ffffff' }
    : { black: '#1c1b18', red: '#b93a28', green: '#17734c', yellow: '#8f5a00', blue: '#2458c9', magenta: '#7b3fc4', cyan: '#0e6f7a', white: '#6d6a61', brightBlack: '#6d6a61', brightWhite: '#1c1b18' };
  return {
    ...all,
    brightRed: all.red, brightGreen: all.green, brightYellow: all.yellow, brightBlue: all.blue, brightMagenta: all.magenta, brightCyan: all.cyan,
    background: v('sheet'), foreground: v('ink'), cursor: v('ink'), cursorAccent: v('sheet'), selectionBackground: dark ? '#4a5f8c88' : '#a9c4ff88',
  };
}

/** The user's own shell in the folder of a task. It goes on while they look at something else. */
export default function Terminal({ run, tota }: { run: Run; tota: Tota }) {
  const place = useRef<HTMLDivElement>(null);
  const [copy, setCopy] = useState<boolean | null>(null);
  const [ended, setEnded] = useState(false);
  const again = useRef<() => void>(() => {});

  useEffect(() => {
    const box = place.current!;
    const scroll = box.closest<HTMLElement>('.scroll')!;
    const screen = new Screen({ fontFamily: getComputedStyle(document.documentElement).getPropertyValue('--mono'), fontSize: 12.5, lineHeight: 1.25, cursorBlink: true, scrollback: 5000, theme: colors(), minimumContrastRatio: 4.5 });
    const fit = new FitAddon();
    screen.loadAddon(fit);
    screen.loadAddon(new WebLinksAddon((_, url) => openLink(url)));
    screen.open(box);

    /** It takes what the page has left. */
    const resize = () => {
      const top = box.getBoundingClientRect().top - scroll.getBoundingClientRect().top + scroll.scrollTop;
      box.style.height = `${Math.max(220, scroll.clientHeight - top - parseFloat(getComputedStyle(scroll).paddingBottom))}px`;
      fit.fit();
    };
    resize();

    let alive = true;
    let key = 0;
    let shown = 0;
    // What is shown again can hold questions from programs, which were answered long ago.
    let replaying = false;
    let early: TermPiece[] | null = [];
    let sent: Promise<unknown> = Promise.resolve();
    const take = (p: TermPiece) => {
      if (p.key !== key || p.n <= shown) return;
      shown = p.n;
      screen.write(p.text);
      if (p.ended) setEnded(true);
    };
    const open = async (fresh: boolean) => {
      early = [];
      const ok = await tota.attempt(async () => {
        const t = await api.openTerm(run.id, screen.cols, screen.rows, fresh);
        if (!alive) return;
        [key, shown] = [t.key, t.n];
        setCopy(t.copy);
        setEnded(t.ended);
        screen.reset();
        replaying = true;
        screen.write(t.text, () => (replaying = false));
      });
      if (!alive) return;
      const waiting = early ?? [];
      early = null;
      waiting.forEach(take);
      if (ok) screen.focus();
      else setEnded(true);
    };
    again.current = () => void open(true);

    const heard = listen<TermPiece>('tota:term', ({ payload: p }) => {
      if (p.id !== run.id) return;
      if (early) early.push(p);
      else take(p);
    });
    void heard.then(() => void (alive && open(false)));

    const typed = screen.onData((text) => {
      // One after the other, or fast typing could arrive in another order.
      if (!replaying && key) sent = sent.then(() => api.writeTerm(run.id, key, text)).catch(() => {});
    });
    const sized = screen.onResize(({ cols, rows }) => void api.resizeTerm(run.id, cols, rows).catch(() => {}));
    const watch = new ResizeObserver(resize);
    watch.observe(scroll);
    // Things above it can come and go too.
    if (box.closest('.run-view')) watch.observe(box.closest('.run-view')!.querySelector('.run-head')!);
    const paint = new MutationObserver(() => (screen.options.theme = colors()));
    paint.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
    return () => {
      alive = false;
      void heard.then((off) => off());
      typed.dispose();
      sized.dispose();
      watch.disconnect();
      paint.disconnect();
      screen.dispose();
    };
  }, [run.id]);

  return (
    <div className="term">
      <div className="term-bar">
        {copy !== null && (
          <span className="term-where" title={copy ? 'The task’s own copy. Your project is not touched' : 'This is your project itself, not a copy'}>
            {copy ? <GitBranch size={13} className="ink-violet" /> : <Folder size={13} className="ink-amber" />}
            {copy ? 'This task’s copy' : `Your ${baseName(run.workspace)} folder`}
          </span>
        )}
        {ended && (
          <button className="btn small" onClick={() => again.current()}>
            <RotateCcw size={13} />
            Start again
          </button>
        )}
      </div>
      <div className="term-screen" ref={place} />
    </div>
  );
}
