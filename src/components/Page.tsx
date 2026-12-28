import React, { useEffect, useRef, useState } from 'react';
import { ChevronRight, Maximize2, Presentation, Wrench, X } from 'lucide-react';
import { api } from '../lib/api';
import { draw, isDark } from '../lib/diagram';
import { prepare } from '../lib/page';
import type { Message } from '../lib/types';
import { still } from './ui';

function useDark() {
  const [dark, setDark] = useState(isDark);
  useEffect(() => {
    const seen = new MutationObserver(() => setDark(isDark()));
    seen.observe(document.documentElement, { attributeFilter: ['data-theme'] });
    return () => seen.disconnect();
  }, []);
  return dark;
}

/** Someone else's words can be in it, so it runs nothing: without allow-scripts there are no scripts, and the page's policy blocks the network. */
export const LOCKS = 'allow-same-origin';

export function Frame({ html, title }: { html: string; title: string }) {
  const [height, setHeight] = useState(0);
  const seen = useRef<ResizeObserver | null>(null);
  useEffect(() => () => seen.current?.disconnect(), []);
  const loaded = (e: React.SyntheticEvent<HTMLIFrameElement>) => {
    const body = e.currentTarget.contentDocument?.body;
    if (!body) return;
    // As tall as what is in it, also after a part is opened. Then only the window scrolls.
    seen.current?.disconnect();
    seen.current = new ResizeObserver(() => setHeight(Math.ceil(body.getBoundingClientRect().height)));
    seen.current.observe(body);
  };
  return <iframe className="page-frame" sandbox={LOCKS} srcDoc={html} title={title} style={{ height }} onLoad={loaded} />;
}

function Page({ run, m, onBroken }: { run: string; m: Message; onBroken?: (why: string[]) => void }) {
  const dark = useDark();
  const [html, setHtml] = useState<string | null>(null);
  const [error, setError] = useState('');
  useEffect(() => {
    let alive = true;
    api.page(run, m.id).then((p) => prepare(p, dark)).then((p) => {
      if (!alive) return;
      setHtml(p.html);
      onBroken?.(p.broken);
    }, () => alive && setError('This page is no longer there.'));
    return () => {
      alive = false;
    };
  }, [run, m.id, dark]);
  if (error) return <div className="line dim">{error}</div>;
  if (!html) return <div className="ghosts" role="status" aria-label="Loading the page"><span /><span /><span /></div>;
  return <Frame html={html} title={m.text} />;
}

/** The pages an agent made for the user, one at a time. */
export default function Pages({ run, pages, chosen, onChoose, onFix }: { /** Asks the agent to mend a diagram. */ onFix?: (text: string) => Promise<unknown>; run: string; pages: Message[]; chosen: string | null; onChoose: (id: string) => void }) {
  const [full, setFull] = useState(false);
  const [broken, setBroken] = useState<{ id: string; why: string[] } | null>(null);
  const m = pages.find((p) => p.id === chosen) ?? pages[pages.length - 1];
  return (
    <div className="page">
      <div className="page-head">
        {pages.length > 1 ? (
          <div className="page-list" role="group" aria-label="Pages">
            {pages.map((p) => (
              <button key={p.id} aria-pressed={p === m} onClick={() => onChoose(p.id)}>{p.text}</button>
            ))}
          </div>
        ) : (
          <h2>{m.text}</h2>
        )}
        <button className="btn icon" title="Show large" aria-label="Show large" onClick={() => setFull(true)}>
          <Maximize2 size={14} />
        </button>
      </div>
      {onFix && broken?.id === m.id && broken.why.length > 0 && (
        <div className="line boxed">
          <span>{broken.why.length === 1 ? 'A diagram could not be drawn.' : `${broken.why.length} diagrams could not be drawn.`}</span>
          <button className="btn" onClick={() => void onFix(`On the page “${m.text}”, ${broken.why.length === 1 ? 'a diagram' : 'some diagrams'} could not be drawn. Fix that and show the whole page again with the same title.\n\n${broken.why.join('\n\n')}`)}>
            <Wrench size={14} className="ink-blue" />
            Ask to fix it
          </button>
        </div>
      )}
      <Page key={m.id} run={run} m={m} onBroken={(why) => setBroken({ id: m.id, why })} />
      {full && <Large run={run} m={m} onClose={() => setFull(false)} />}
    </div>
  );
}

function Large({ run, m, onClose }: { run: string; m: Message; onClose: () => void }) {
  const box = useRef<HTMLDialogElement>(null);
  useEffect(() => box.current?.showModal(), []);
  const close = () => {
    if (still()) return onClose();
    box.current?.animate({ opacity: 0 }, { duration: 110, easing: 'ease-in', fill: 'forwards' });
    window.setTimeout(onClose, 110);
  };
  return (
    <dialog ref={box} className="shot-full page-full" aria-label={m.text} onClose={onClose} onCancel={(e) => { e.preventDefault(); close(); }} onMouseDown={(e) => e.target === e.currentTarget && close()}>
      <div className="shot-head">
        <h2>{m.text}</h2>
        <button className="btn icon" aria-label="Close" onClick={close}>
          <X size={15} />
        </button>
      </div>
      <div className="shot-scroll">
        <Page run={run} m={m} />
      </div>
    </dialog>
  );
}

/** Where a page was made, in the conversation. */
export function PageCard({ m, onOpen }: { m: Message; onOpen: () => void }) {
  return (
    <button className="thread-card" onClick={onOpen}>
      <span className="thread-mark blue"><Presentation size={14} aria-hidden /></span>
      <span className="family-text">
        <span className="family-title">{m.text}</span>
        <span className="dim">Page</span>
      </span>
      <ChevronRight size={15} className="run-chev" />
    </button>
  );
}

/** A diagram in an answer or a description. Until its text is whole, and when it can't be drawn, the text shows. */
export function Diagram({ text, children }: { text: string; children: React.ReactNode }) {
  const dark = useDark();
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    // An answer that is still being written changes many times a second.
    const wait = window.setTimeout(() => draw(text, dark).then((s) => alive && setSrc(s), () => alive && setSrc(null)), 250);
    return () => {
      alive = false;
      window.clearTimeout(wait);
    };
  }, [text, dark]);
  return src ? <div className="diagram"><img src={src} alt="Diagram" /></div> : <>{children}</>;
}
