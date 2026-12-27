import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Code2, ExternalLink, X } from 'lucide-react';
import { errorText } from '../lib/api';
import { plural } from '../lib/format';
import { hostOf } from '../lib/pr';
import { highlight, languageOf } from '../lib/highlight';
import { Tokens } from './Code';
import { openLink, still } from './ui';

export interface OpenFile {
  path: string;
  line?: number | null;
}

const LIMIT = 5000;

/** A whole file, read-only, over the page. Escape or a click outside closes it. */
export default function CodeFile({
  file,
  read,
  link,
  onEditor,
  onClose,
}: {
  file: OpenFile;
  read: (path: string) => Promise<string>;
  /** Its page on GitHub or GitLab. */
  link?: (path: string, line?: number | null) => string;
  onEditor?: (path: string, line?: number | null) => void;
  onClose: () => void;
}) {
  const box = useRef<HTMLDialogElement>(null);
  const [text, setText] = useState<string | null>(null);
  const [error, setError] = useState('');
  useEffect(() => box.current?.showModal(), []);
  useEffect(() => {
    let gone = false;
    read(file.path).then((t) => !gone && setText(t), (e) => !gone && setError(errorText(e)));
    return () => {
      gone = true;
    };
  }, [file.path]);
  const lines = useMemo(() => (text === null ? [] : highlight(text.replace(/\n$/, ''), languageOf(file.path))), [text, file.path]);
  useEffect(() => {
    if (text !== null && file.line) box.current?.querySelector(`[data-line="${file.line}"]`)?.scrollIntoView({ block: 'center' });
  }, [text, file.line]);

  const close = () => {
    if (still()) return onClose();
    box.current?.animate({ opacity: 0, transform: 'translateX(16px)' }, { duration: 130, easing: 'ease-in', fill: 'forwards' });
    window.setTimeout(onClose, 130);
  };
  const slash = file.path.lastIndexOf('/') + 1;
  return (
    <dialog ref={box} className="code-file" aria-label={file.path} onClose={onClose} onCancel={(e) => { e.preventDefault(); close(); }} onMouseDown={(e) => e.target === e.currentTarget && close()}>
      <div className="code-file-in">
        <header>
          <div>
            <h2>{file.path.slice(slash)}</h2>
            <p className="mono dim">{file.path}</p>
          </div>
          {onEditor && (
            <button className="btn" onClick={() => onEditor(file.path, file.line)}>
              <Code2 size={14} />
              Open in editor
            </button>
          )}
          {link && (
            <button className="btn" onClick={() => openLink(link(file.path, file.line))}>
              {hostOf(link(file.path))}
              <ExternalLink size={13} />
            </button>
          )}
          <button className="btn icon" aria-label="Close" onClick={close}>
            <X size={15} />
          </button>
        </header>
        <div className="code-file-body" tabIndex={0}>
          {error ? (
            <p className="diff-empty minus">{error}</p>
          ) : text === null ? (
            <p className="diff-empty schedule-wait">Loading…</p>
          ) : text === '' ? (
            <p className="diff-empty">This file is empty.</p>
          ) : (
            <div className="diff-rows">
              {lines.slice(0, LIMIT).map((l, i) => (
                <div key={i} className={`row ${i + 1 === file.line ? 'here' : ''}`} data-line={i + 1}>
                  <span className="no">{i + 1}</span>
                  <span className="code">{l.length ? <Tokens line={l} /> : ' '}</span>
                </div>
              ))}
              {lines.length > LIMIT && <div className="diff-empty">{plural(lines.length - LIMIT, 'more line')} not shown.</div>}
            </div>
          )}
        </div>
      </div>
    </dialog>
  );
}
