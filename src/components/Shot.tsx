import React, { useEffect, useRef, useState } from 'react';
import { X } from 'lucide-react';
import { api } from '../lib/api';
import type { Message } from '../lib/types';
import { useKept } from '../lib/pictures';
import { still } from './ui';

/** A picture the agent took of the running app. Click to see it in full. */
export default function Shot({ run, m }: { run: string; m: Message }) {
  const { src, gone } = useKept(`${run}:${m.id}`, () => api.shot(run, m.id));
  const [full, setFull] = useState(false);
  if (gone) return null;
  return (
    <figure className="shot">
      <button disabled={!src} onClick={() => setFull(true)} aria-label={`Enlarge: ${m.text}`}>
        {src && <img src={src} alt={m.text} />}
      </button>
      <figcaption>{m.text}</figcaption>
      {full && src && <Full src={src} caption={m.text} onClose={() => setFull(false)} />}
    </figure>
  );
}

/** One to add to a pull request, or not. */
export function PickShot({ run, m, on, onChange }: { run: string; m: Message; on: boolean; onChange: (on: boolean) => void }) {
  const { src, gone } = useKept(`${run}:${m.id}`, () => api.shot(run, m.id));
  if (gone) return null;
  return (
    <label className="shot pick" title={m.text}>
      <span className="pick-face">
        {src && <img src={src} alt="" />}
        <input type="checkbox" checked={on} onChange={(e) => onChange(e.target.checked)} />
      </span>
      <span className="pick-name">{m.text}</span>
    </label>
  );
}

export function Full({ src, caption, onClose }: { src: string; caption: string; onClose: () => void }) {
  const box = useRef<HTMLDialogElement>(null);
  useEffect(() => box.current?.showModal(), []);
  const close = () => {
    if (still()) return onClose();
    box.current?.animate({ opacity: 0 }, { duration: 110, easing: 'ease-in', fill: 'forwards' });
    window.setTimeout(onClose, 110);
  };
  return (
    <dialog ref={box} className="shot-full" aria-label={caption} onClose={onClose} onCancel={(e) => { e.preventDefault(); close(); }} onMouseDown={(e) => e.target === e.currentTarget && close()}>
      <div className="shot-head">
        <h2>{caption}</h2>
        <button className="btn icon" aria-label="Close" onClick={close}>
          <X size={15} />
        </button>
      </div>
      <div className="shot-scroll">
        <img src={src} alt={caption} />
      </div>
    </dialog>
  );
}
