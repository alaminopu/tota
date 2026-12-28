import { useEffect, useState } from 'react';
import type { Run } from './types';
import type { Tota } from './useTota';

/** A picture waiting to be sent, as a data address. */
export interface Picture {
  id: string;
  name: string;
  src: string;
}

export const MAX_PICTURES = 8;
/** Models get nothing out of more, and some refuse it. */
const MAX_SIDE = 2000;
const MAX_LENGTH = 3_500_000;
const READABLE = /^data:image\/(png|jpeg|webp|gif);base64,/;
/** What a message says that is only a picture. */
export const ONLY_PICTURES = 'See the picture.';

/** The pictures in what was pasted or dropped. Copied cells and text often bring a picture of themselves, which nobody meant. */
export function picturesIn(data: Pick<DataTransfer, 'files' | 'types'>): File[] {
  if (data.types.includes('text/plain')) return [];
  return [...data.files].filter((f) => f.type.startsWith('image/'));
}

const load = (src: string) =>
  new Promise<HTMLImageElement>((ok, no) => {
    const img = new Image();
    img.onload = () => ok(img);
    img.onerror = () => no(new Error());
    img.src = src;
  });
const address = (file: Blob) =>
  new Promise<string>((ok, no) => {
    const r = new FileReader();
    r.onload = () => ok(String(r.result));
    r.onerror = () => no(new Error());
    r.readAsDataURL(file);
  });

/** Keeps the shape and never makes it bigger. */
export function fit(width: number, height: number) {
  const by = Math.min(1, MAX_SIDE / Math.max(width, height));
  return [Math.max(1, Math.round(width * by)), Math.max(1, Math.round(height * by))];
}

/** Ready to send: a kind that models read, and no larger than useful. */
export async function readPicture(file: File): Promise<Picture> {
  const name = file.name || 'Picture';
  try {
    const src = await address(file);
    const img = await load(src);
    const [w, h] = fit(img.naturalWidth, img.naturalHeight);
    const done = (s: string) => ({ id: crypto.randomUUID(), name, src: s });
    if (READABLE.test(src) && w === img.naturalWidth && src.length <= MAX_LENGTH) return done(src);
    const canvas = document.createElement('canvas');
    [canvas.width, canvas.height] = [w, h];
    const c = canvas.getContext('2d')!;
    c.drawImage(img, 0, 0, w, h);
    const sharp = canvas.toDataURL('image/png');
    if (sharp.length <= MAX_LENGTH) return done(sharp);
    // A photo. JPEG has no transparency, which would turn black.
    c.globalCompositeOperation = 'destination-over';
    c.fillStyle = '#fff';
    c.fillRect(0, 0, w, h);
    return done(canvas.toDataURL('image/jpeg', 0.85));
  } catch {
    throw new Error(`${name} could not be opened as a picture.`);
  }
}

/** The model that would get a picture and can't see it. */
export function blindModel(tota: Tota, run: Run | null, workspace?: string): string | null {
  const { pi, config } = tota;
  if (!pi?.blind?.length) return null;
  const own = run?.model || (workspace && config?.workspaces[workspace]?.model);
  if (!own && config?.agent === 'claude-code') return null;
  const model = own || `${pi.defaultProvider}/${pi.defaultModel || pi.recommended[pi.defaultProvider]}`;
  return pi.blind.includes(model) ? model.slice(model.indexOf('/') + 1) : null;
}

// Pictures never change, and the same one shows in more than one place.
const known = new Map<string, Promise<string>>();
/** Loads a kept picture. `gone` when it is no longer there. */
export function useKept(key: string, get: () => Promise<string>): { src: string | null; gone: boolean } {
  const [state, setState] = useState<{ src: string | null; gone: boolean }>({ src: null, gone: false });
  useEffect(() => {
    let alive = true;
    let got = known.get(key);
    if (!got) {
      got = get();
      known.set(key, got);
      got.catch(() => known.delete(key));
      if (known.size > 40) known.delete(known.keys().next().value!);
    }
    got.then((src) => alive && setState({ src, gone: false }), () => alive && setState({ src: null, gone: true }));
    return () => {
      alive = false;
    };
  }, [key]);
  return state;
}
