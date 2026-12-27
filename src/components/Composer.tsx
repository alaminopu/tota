import React, { useEffect, useRef, useState } from 'react';
import { ArrowUp, ChevronDown, Folder, GitBranch } from 'lucide-react';
import type { Mode, Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { baseName, isActive, plural } from '../lib/format';
import { ModeIcon, useMarker } from './ui';

const HINTS: Record<Mode, string> = {
  code: 'Describe a change to make…',
  review: 'What should be reviewed? For example: my uncommitted changes, or PR 12',
  ask: 'Ask about this codebase…',
};

/** Unsent text and choices. Kept by the app, so every box shows the same draft and closing one loses nothing. */
export function useDrafts() {
  const [texts, setTexts] = useState<Record<string, string>>({});
  const [options, setOptions] = useState({ mode: 'code' as Mode, planFirst: false, withLocal: false });
  /** Drafts being sent, by task id or `new`. */
  const [sending, setSending] = useState<Record<string, boolean>>({});
  const locks = useRef(new Set<string>());
  return { texts, setTexts, options, setOptions, sending, setSending, locks: locks.current };
}

/** The bar at the bottom: starts a task, or replies to the open one. */
export default function Composer({
  tota,
  run,
  onStarted,
  drafts,
}: {
  tota: Tota;
  run: Run | null;
  onStarted: (id: string) => void;
  drafts: ReturnType<typeof useDrafts>;
}) {
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const { mode, planFirst, withLocal } = drafts.options;
  const choose = (change: Partial<typeof drafts.options>) => drafts.setOptions((o) => ({ ...o, ...change }));
  const key = run?.id ?? 'new';
  const text = drafts.texts[key] ?? '';
  const busy = !!drafts.sending[key];
  const setText = (v: string) => drafts.setTexts((d) => ({ ...d, [key]: v }));
  const ws = tota.workspace;
  const projects = tota.config?.recentWorkspaces ?? [];
  const closed = run?.outcome === 'discarded';
  const modes = useMarker<HTMLDivElement>();
  const branch = run ? run.branch : ws?.isGit && ws.branch;

  useEffect(() => {
    const el = inputRef.current;
    if (!el) return;
    el.style.height = 'auto';
    el.style.height = `${Math.min(el.scrollHeight, 180)}px`;
  }, [text, key]);

  const submit = async () => {
    const prompt = text.trim();
    if (!prompt || drafts.locks.has(key)) return;
    drafts.locks.add(key);
    drafts.setSending((s) => ({ ...s, [key]: true }));
    const ok = await tota.attempt(async () => {
      if (run) {
        await api.send(run.id, prompt);
        return;
      }
      const started = await api.start({
        prompt,
        mode,
        workspace: ws!.path,
        planFirst: mode === 'code' && planFirst,
        includeUncommitted: mode === 'code' && withLocal && ws!.changedFiles > 0,
      });
      onStarted(started.id);
    });
    if (ok) setText('');
    drafts.locks.delete(key);
    drafts.setSending((s) => ({ ...s, [key]: false }));
  };

  if (closed) return null;
  return (
    <div className="shelf">
      <div className="composer">
        <textarea
          ref={inputRef}
          rows={1}
          value={text}
          disabled={!ws?.exists}
          readOnly={busy}
          aria-label={run ? 'Reply to this task' : 'New task'}
          placeholder={run ? (isActive(run.status) ? 'Steer this task…' : 'Ask for a change or follow up…') : HINTS[mode]}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void submit();
            }
          }}
        />
        <div className="composer-bar">
          {!run && (
            <>
              <div className="segmented" role="radiogroup" aria-label="Task type" ref={modes}>
                {(['code', 'review', 'ask'] as Mode[]).map((m) => (
                  <button key={m} role="radio" aria-checked={mode === m} onClick={() => choose({ mode: m })}>
                    <ModeIcon mode={m} bare />
                    {m[0].toUpperCase() + m.slice(1)}
                  </button>
                ))}
              </div>
              {mode === 'code' ? (
                <label className="check" title="The agent investigates, then waits for you to approve its plan">
                  <input type="checkbox" checked={planFirst} onChange={(e) => choose({ planFirst: e.target.checked })} />
                  Plan first
                </label>
              ) : (
                <span className="composer-note">Read-only</span>
              )}
            </>
          )}
          <button className="send" aria-label="Send" disabled={!text.trim() || busy || !ws?.exists} onClick={() => void submit()}>
            <ArrowUp size={16} strokeWidth={2.4} />
          </button>
        </div>
      </div>
      <div className="shelf-foot">
        <span className="shelf-item">
          <Folder size={12} />
          <span className="shelf-text">{run ? baseName(run.workspace) : ws?.name}</span>
          {!run && projects.length > 1 && (
            <>
              <ChevronDown size={11} />
              <select aria-label="Project for this task" value={ws?.path} onChange={(e) => void tota.attempt(() => tota.openWorkspace(e.target.value))}>
                {projects.map((p) => (
                  <option key={p} value={p}>
                    {baseName(p)}
                  </option>
                ))}
              </select>
            </>
          )}
        </span>
        {branch && (
          <span className="shelf-item">
            <GitBranch size={12} />
            <span className="shelf-text">{!run && mode === 'code' ? `new branch from ${branch}` : branch}</span>
          </span>
        )}
        {!run && mode === 'code' && !!ws?.changedFiles && (
          <label className="check" title="Otherwise the task starts from your last commit">
            <input type="checkbox" checked={withLocal} onChange={(e) => choose({ withLocal: e.target.checked })} />
            Include {plural(ws.changedFiles, 'uncommitted file')}
          </label>
        )}
      </div>
    </div>
  );
}
