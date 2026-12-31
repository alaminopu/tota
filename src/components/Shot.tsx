import React, { useEffect, useRef, useState } from 'react';
import { Pause, Play, X } from 'lucide-react';
import { api } from '../lib/api';
import type { Message } from '../lib/types';
import { useKept } from '../lib/pictures';
import { still } from './ui';

/** A picture the agent took of the running app, or its video. Click to see it in full. */
export default function Shot({ run, m }: { run: string; m: Message }) {
  const { src, gone } = useKept(`${run}:${m.id}`, () => api.shot(run, m.id));
  const [full, setFull] = useState(false);
  if (gone) return null;
  return (
    <figure className="shot">
      <button className={m.video ? 'film' : undefined} disabled={!src} onClick={() => setFull(true)} aria-label={`${m.video ? 'Open video' : 'Enlarge'}: ${m.text}`}>
        {src && <img src={src} alt={m.text} />}
        {m.video && <span className="film-mark"><Play size={18} aria-hidden /></span>}
      </button>
      <figcaption>{m.text}</figcaption>
      {full && src && (
        <Full src={src} caption={m.text} onClose={() => setFull(false)}>
          {m.video && <Film run={run} m={m} poster={src} />}
        </Full>
      )}
    </figure>
  );
}

export const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;

/** A video with its controls. It starts when you press play. */
export function Film({ run, m, poster }: { run: string; m: Message; poster: string }) {
  const video = useRef<HTMLVideoElement>(null);
  const [src, setSrc] = useState<string>();
  const [error, setError] = useState('');
  const [playing, setPlaying] = useState(false);
  const [at, setAt] = useState(0);
  const [length, setLength] = useState(0);
  useEffect(() => {
    let alive = true;
    api.video(run, m.id).then((s) => alive && setSrc(s), () => alive && setError('This video is no longer there.'));
    return () => {
      alive = false;
    };
  }, [run, m.id]);
  // The browser says where it is only a few times a second.
  useEffect(() => {
    if (!playing) return;
    let next = requestAnimationFrame(function follow() {
      setAt(video.current?.currentTime ?? 0);
      next = requestAnimationFrame(follow);
    });
    return () => cancelAnimationFrame(next);
  }, [playing]);
  const toggle = () => {
    const v = video.current;
    if (!v || !length) return;
    if (v.paused) void v.play().catch(() => setError('This video can’t be played here.'));
    else v.pause();
  };
  // Some kinds of video only tell once they were played.
  const measure = (v: HTMLVideoElement) => Number.isFinite(v.duration) && setLength(v.duration);
  return (
    <div className="film-box">
      <video
        ref={video} src={src} poster={poster} aria-label={m.text} muted playsInline preload="auto" onClick={toggle}
        onLoadedMetadata={(e) => measure(e.currentTarget)} onDurationChange={(e) => measure(e.currentTarget)}
        onPlay={() => setPlaying(true)} onPause={(e) => { setPlaying(false); setAt(e.currentTarget.currentTime); }} onError={() => src && setError('This video can’t be played here.')}
      />
      {error ? (
        <p className="film-bar dim" role="alert">{error}</p>
      ) : (
        <div className="film-bar">
          <button className="btn icon" aria-disabled={!length} aria-label={playing ? 'Pause' : 'Play'} onClick={toggle}>
            {playing ? <Pause size={15} /> : <Play size={15} />}
          </button>
          <input
            type="range" min={0} max={Math.ceil(length * 10) / 10 || 1} step={0.1} value={at} disabled={!length}
            aria-label="Position" aria-valuetext={`${clock(at)} of ${clock(length)}`}
            style={{ '--done': `${length ? Math.min(100, (at / length) * 100) : 0}%` } as React.CSSProperties}
            onChange={(e) => {
              const to = Number(e.target.value);
              setAt(to);
              if (video.current) video.current.currentTime = to;
            }}
          />
          <span className="film-time">{clock(at)} / {clock(length)}</span>
        </div>
      )}
    </div>
  );
}

export function Full({ src, caption, onClose, children }: { src: string; caption: string; onClose: () => void; /** Instead of the picture. */ children?: React.ReactNode }) {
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
      {children || (
        <div className="shot-scroll">
          <img src={src} alt={caption} />
        </div>
      )}
    </dialog>
  );
}
