import React, { useState } from 'react';
import { ImageOff, LoaderCircle, X } from 'lucide-react';
import { api } from '../lib/api';
import { useKept, type Picture } from '../lib/pictures';
import { Full } from './Shot';

/** Pictures that go along with the message being written. */
export function Waiting({ pictures, disabled, onRemove }: { pictures: Picture[]; disabled: boolean; onRemove: (id: string) => void }) {
  const [full, setFull] = useState<Picture | null>(null);
  if (!pictures.length) return null;
  return (
    <ul className="pictures" aria-label="Pictures to send">
      {pictures.map((p) => (
        <li key={p.id}>
          <button className="picture" aria-label={`Enlarge ${p.name}`} title={p.name} disabled={!p.src} onClick={() => setFull(p)}>
            {p.src ? <img src={p.src} alt="" /> : <LoaderCircle size={15} className="spin" />}
          </button>
          <button className="picture-remove" aria-label={`Remove ${p.name}`} title="Remove" disabled={disabled} onClick={() => onRemove(p.id)}>
            <X size={11} strokeWidth={2.6} />
          </button>
        </li>
      ))}
      {full && <Full src={full.src} caption={full.name} onClose={() => setFull(null)} />}
    </ul>
  );
}

/** Pictures the user sent, above what they wrote. */
export function Sent({ run, names }: { run: string; names: string[] }) {
  return (
    <div className="pictures sent">
      {names.map((n, i) => (
        <One key={n} run={run} name={n} label={names.length > 1 ? `Picture ${i + 1}` : 'Picture'} />
      ))}
    </div>
  );
}

function One({ run, name, label }: { run: string; name: string; label: string }) {
  const { src, gone } = useKept(`${run}:${name}`, () => api.picture(run, name));
  const [full, setFull] = useState(false);
  if (gone)
    return (
      <span className="picture gone" title="This picture is no longer there">
        <ImageOff size={16} />
      </span>
    );
  return (
    <>
      <button className="picture" disabled={!src} aria-label={`Enlarge ${label.toLowerCase()}`} onClick={() => setFull(true)}>
        {src && <img src={src} alt={label} />}
      </button>
      {full && src && <Full src={src} caption={label} onClose={() => setFull(false)} />}
    </>
  );
}
