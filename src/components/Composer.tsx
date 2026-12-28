import React, { useEffect, useRef, useState } from 'react';
import { ArrowUp, CheckCheck, Eye, Folder, GitBranch, ListChecks, Pencil, Rocket } from 'lucide-react';
import type { Access, Mode, Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { baseName, canEdit, isActive, plural } from '../lib/format';
import Picker from './Picker';
import { ModeIcon, useMarker, radio, radioKeys } from './ui';

const HINTS: Record<Mode, string> = {
  code: 'Describe a change to make',
  review: 'What should be reviewed? For example: my uncommitted changes, or PR 12',
  ask: 'Ask about the code',
};

export const ACCESS: Record<Access, { label: string; icon: React.ReactNode; note: Record<Mode, string> }> = {
  read: {
    label: 'Read only',
    icon: <Eye size={14} />,
    note: { code: 'Suggests the change, edits nothing', review: 'Reports problems, edits nothing', ask: 'Answers you, edits nothing' },
  },
  plan: {
    label: 'Plan first',
    icon: <ListChecks size={14} />,
    note: { code: 'You approve a plan before it edits', review: 'You approve the fixes before it edits', ask: 'You approve a plan before it edits' },
  },
  edit: {
    label: 'Edit',
    icon: <Pencil size={14} />,
    note: { code: 'Works in a copy, then you review it', review: 'Also fixes what it finds, in a copy', ask: 'Edits when you ask, in a copy' },
  },
  free: {
    label: 'Don’t ask',
    icon: <CheckCheck size={14} />,
    note: { code: 'Edits and runs commands without asking', review: 'Fixes what it finds without asking', ask: 'Edits and runs commands without asking' },
  },
  auto: {
    label: 'Autopilot',
    icon: <Rocket size={14} />,
    note: { code: 'Opens the pull request, fixes failing checks', review: 'Fixes what it finds, opens the pull request', ask: 'If you ask for a change, opens the pull request' },
  },
};

/** Unsent text and choices. Kept by the app, so every box shows the same draft and closing one loses nothing. */
export function useDrafts() {
  const [texts, setTexts] = useState<Record<string, string>>({});
  const [options, setOptions] = useState({ mode: 'code' as Mode, withLocal: null as boolean | null });
  /** What the task may do, by task id or kind of new task. Unset means the default. */
  const [access, setAccess] = useState<Record<string, Access | undefined>>({});
  /** Drafts being sent, by task id or `new`. */
  const [sending, setSending] = useState<Record<string, boolean>>({});
  const locks = useRef(new Set<string>());
  return { texts, setTexts, options, setOptions, access, setAccess, sending, setSending, locks: locks.current };
}

/** The bar at the bottom: starts a task, or replies to the open one. */
export default function Composer({
  tota,
  run,
  project,
  parent,
  onStarted,
  drafts,
}: {
  tota: Tota;
  run: Run | null;
  /** New tasks go here, and nowhere else. */
  project?: string | null;
  /** The task the new one belongs to. */
  parent?: string | null;
  onStarted: (id: string) => void;
  drafts: ReturnType<typeof useDrafts>;
}) {
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const { mode } = drafts.options;
  const choose = (change: Partial<typeof drafts.options>) => drafts.setOptions((o) => ({ ...o, ...change }));
  const key = run?.id ?? (parent ? `sub:${parent}` : project ? `new:${project}` : 'new');
  const text = drafts.texts[key] ?? '';
  const busy = !!drafts.sending[key];
  const setText = (v: string) => drafts.setTexts((d) => ({ ...d, [key]: v }));
  const ws = run || !project || tota.workspace?.path === project ? tota.workspace : null;
  const projects = tota.config?.recentWorkspaces ?? [];
  const closed = run?.outcome === 'discarded';
  const modes = useMarker<HTMLDivElement>();
  // Only Code starts with edits on. A read-only task can be switched once it has finished.
  const canSwitch = !run || !isActive(run.status);
  // A task that edits already has its copy. How much it asks can change while it works.
  const edits = !!run && canEdit(run);
  const slot = run?.id ?? `${ws?.path}:${mode}`;
  const usual = (ws && tota.config?.workspaces[ws.path]?.access) || 'edit';
  const access = edits ? (run.autopilot ? 'auto' : run.noAsk ? 'free' : 'edit') : drafts.access[slot] ?? (!run && mode === 'code' ? usual : 'read');
  /** Sending this makes a new copy of the project. */
  const copies = canSwitch && !edits && access !== 'read';
  const canAddLocal = copies && !!ws?.changedFiles && (!run || run.workspace === ws.path);
  // Reviews and questions are often about the work you have not committed yet.
  const withLocal = drafts.options.withLocal ?? ((run?.mode ?? mode) !== 'code' && access !== 'auto');
  const branch = run && (!copies || run.workspace !== ws?.path) ? (run.branch ?? run.baseBranch) : ws?.isGit && ws.branch;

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
        await api.send(run.id, prompt, copies ? { planFirst: access === 'plan', autopilot: access === 'auto', noAsk: access === 'auto' || access === 'free', includeUncommitted: canAddLocal && withLocal } : undefined);
        return;
      }
      const started = await api.start({
        prompt,
        mode,
        workspace: ws!.path,
        planFirst: access === 'plan',
        autopilot: access === 'auto',
        noAsk: access === 'auto' || access === 'free',
        canEdit: copies,
        includeUncommitted: canAddLocal && withLocal,
        parent: parent ?? undefined,
      });
      onStarted(started.id);
    });
    if (ok) {
      setText('');
      // Editing is never left on by accident where it is not the default.
      if (run || mode !== 'code') drafts.setAccess((a) => ({ ...a, [slot]: undefined }));
    }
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
          placeholder={run ? (isActive(run.status) ? 'Steer this task…' : 'Ask for a change or follow up…') : `${HINTS[mode]}${mode !== 'review' ? `${project ? ` in ${baseName(project)}` : ''}…` : ''}`}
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
              <div className="segmented" role="radiogroup" aria-label="Task type" ref={modes} onKeyDown={radioKeys}>
                {(['code', 'review', 'ask'] as Mode[]).map((m) => (
                  <button key={m} {...radio(mode === m)} onClick={() => choose({ mode: m })}>
                    <ModeIcon mode={m} bare />
                    {m[0].toUpperCase() + m.slice(1)}
                  </button>
                ))}
              </div>
            </>
          )}
          {(canSwitch || edits) && (
            <Picker
              label="What the task may do"
              className={`access ${access}`}
              value={access}
              disabled={busy}
              options={(edits ? (['edit', 'free', 'auto'] as Access[]) : (Object.keys(ACCESS) as Access[])).map((a) => ({ value: a, label: ACCESS[a].label, icon: ACCESS[a].icon, note: ACCESS[a].note[run?.mode ?? mode] }))}
              onChange={(a) => edits ? void tota.attempt(() => api.setAccess(run.id, a as 'edit' | 'free' | 'auto')) : drafts.setAccess((all) => ({ ...all, [slot]: a }))}
            />
          )}
          <button className="send" aria-label="Send" disabled={!text.trim() || busy || !ws?.exists} onClick={() => void submit()}>
            <ArrowUp size={16} strokeWidth={2.4} />
          </button>
        </div>
      </div>
      <div className="shelf-foot">
        {!run && !project && ws && projects.length > 1 ? (
          <Picker
            label="Project for this task"
            className="quiet"
            value={ws.path}
            options={projects.map((p) => ({ value: p, label: baseName(p), icon: <Folder size={13} /> }))}
            onChange={(p) => void tota.attempt(async () => (await tota.openWorkspace(p)) === null && tota.say(`Folder not found: ${p}`, true))}
          />
        ) : (
          <span className="shelf-item">
            <Folder size={12} />
            <span className="shelf-text">{run ? baseName(run.workspace) : project ? baseName(project) : ws?.name}</span>
          </span>
        )}
        {branch && (
          <span className="shelf-item">
            <GitBranch size={12} />
            <span className="shelf-text">{copies ? `new branch from ${branch}` : branch}</span>
          </span>
        )}
        {canAddLocal && (
          <label className="check" title="Otherwise the task starts from your last commit">
            <input type="checkbox" checked={withLocal} onChange={(e) => choose({ withLocal: e.target.checked })} />
            Include {plural(ws.changedFiles, 'uncommitted file')}
          </label>
        )}
      </div>
    </div>
  );
}
