import React, { useEffect, useRef, useState } from 'react';
import { AlertTriangle, ArrowUpRight, CircleCheck } from 'lucide-react';
import Composer, { useDrafts } from './components/Composer';
import { api } from './lib/api';
import { baseName } from './lib/format';
import { useTota } from './lib/useTota';

/** How long it says that the task has started, before it goes away by itself. */
const SAID = 1800;

/** The small window that starts a task from any app. */
export default function Quick() {
  const tota = useTota({ small: true });
  const drafts = useDrafts();
  const [started, setStarted] = useState<{ id: string; project: string; queued: boolean } | null>(null);
  const timer = useRef(0);

  const close = () => {
    window.clearTimeout(timer.current);
    setStarted(null);
    void api.closeQuick();
  };
  const latest = useRef(close);
  latest.current = close;
  useEffect(() => {
    // Lists that are open close first, and stop the key from getting here.
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && !e.defaultPrevented && latest.current();
    // Back again means another task, not the word about the last one.
    const write = () => {
      window.clearTimeout(timer.current);
      setStarted(null);
      document.querySelector('textarea')?.focus();
    };
    const keep = (e: DragEvent) => e.dataTransfer?.types.includes('Files') && e.preventDefault();
    window.addEventListener('keydown', onKey);
    window.addEventListener('focus', write);
    window.addEventListener('dragover', keep);
    window.addEventListener('drop', keep);
    return () => {
      window.clearTimeout(timer.current);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('focus', write);
      window.removeEventListener('dragover', keep);
      window.removeEventListener('drop', keep);
    };
  }, []);
  const ready = !!tota.workspace && !started;
  useEffect(() => {
    if (ready) document.querySelector('textarea')?.focus();
  }, [ready]);

  return (
    <div className="quick">
      <div className="quick-head" data-tauri-drag-region>New task</div>
      {tota.fatal ? (
        <p className="quick-said">{tota.fatal}</p>
      ) : started ? (
        <div className="quick-said" role="status">
          <CircleCheck size={26} />
          <strong>{started.queued ? 'Added to the queue of' : 'Started in'} {started.project}</strong>
          <button className="btn small" onClick={() => {
              window.clearTimeout(timer.current);
              void api.openInWindow(started.id).then(() => setStarted(null));
            }}>
            <ArrowUpRight size={13} />
            Open
          </button>
        </div>
      ) : (
        tota.config && (
          <Composer
            tota={tota}
            run={null}
            drafts={drafts}
            onStarted={(id, queued) => {
              setStarted({ id, project: baseName(tota.workspace!.path), queued });
              timer.current = window.setTimeout(() => latest.current(), SAID);
            }}
          />
        )
      )}
      <div className={`toast ${tota.toast ? 'show' : ''} ${tota.toast?.bad ? 'bad' : ''}`} role="status">
        {tota.toast && <AlertTriangle size={15} />}
        <span>{tota.toast?.text}</span>
      </div>
    </div>
  );
}
