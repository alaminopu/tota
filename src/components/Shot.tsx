import React, { useEffect, useRef, useState } from 'react';
import { X } from 'lucide-react';
import { api } from '../lib/api';
import type { Message } from '../lib/types';
import { still } from './ui';

// Pictures never change, and the same one shows in the conversation and with the result.
const known = new Map<string, Promise<string>>();
function picture(run: string, message: string) {
  const key = `${run}:${message}`;
  let got = known.get(key);
  if (!got) {
    got = api.shot(run, message);
    known.set(key, got);
    got.catch(() => known.delete(key));
    if (known.size > 40) known.delete(known.keys().next().value!);
  }
  return got;
}

/** A picture the agent took of the running app. Click to see it in full. */
export default function Shot({ run, m }: { run: string; m: Message }) {
  const [src, setSrc] = useState<string | null>(null);
  const [gone, setGone] = useState(false);
  const [full, setFull] = useState(false);
  useEffect(() => {
    let alive = true;
    picture(run, m.id).then((s) => alive && setSrc(s), () => alive && setGone(true));
    return () => {
      alive = false;
    };
  }, [run, m.id]);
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

function Full({ src, caption, onClose }: { src: string; caption: string; onClose: () => void }) {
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
