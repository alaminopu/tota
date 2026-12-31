import React, { useEffect, useRef, useState } from 'react';
import { ArrowUp, Bug, Sparkles, CheckCheck, Workflow as WorkflowIcon, Eye, EyeOff, Folder, GitBranch, ImagePlus, Hand, ListChecks, ListPlus, Pencil, Rocket, Zap } from 'lucide-react';
import type { Access, Kind, Mode, Run, Workflow } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { plansDay } from '../lib/plan';
import { isShared, NONE, stepsOf, TOTAS, USUAL, usualOf, workflowsOf } from '../lib/flow';
import { baseName, canEdit, isActive, plural } from '../lib/format';
import { blindModel, MAX_PICTURES, ONLY_PICTURES, picturesIn, readPicture, type Picture } from '../lib/pictures';
import Picker, { type Option } from './Picker';
import { Waiting } from './Pictures';
import { ModeIcon } from './ui';

/** Not the id of a workflow, which can have any other name. */
const RESEARCH = 'ask:research';

const HINTS: Record<Kind, string> = {
  code: 'Describe a change to make',
  review: 'What should be reviewed? For example: my uncommitted changes, or PR 12',
  ask: 'Ask about the code',
  research: 'Find out and decide how to do something',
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

export const FlowIcon = ({ w, size = 14 }: { w: Workflow; size?: number }) => (w.id === 'feature' ? <Sparkles size={size} /> : w.start === 'bug' ? <Bug size={size} /> : <WorkflowIcon size={size} />);

/** In a line: its own steps between the start and the pull request. */
export function noteOf(w: Workflow): string {
  const names = stepsOf(w).filter((s) => !['pr', ...(w.start === 'bug' ? [] : ['fix'])].includes(s.id)).map((s, i) => (i ? s.name.toLowerCase() : s.name));
  return names.join(', ');
}

const optionOf = (w: Workflow): Option<string> => ({ value: w.id, label: w.name, icon: <FlowIcon w={w} />, note: noteOf(w), from: isShared(w.id) ? 'From the project' : undefined });

/** The workflows to choose from, for a setting. */
export function FlowPicker({ tota, path, label, value, onChange, usual }: { tota: Tota; /** Offer what this project shares too. */ path?: string; label: string; value: string; onChange: (id: string) => void; /** Offer the project's own as well. */ usual?: boolean }) {
  const all = workflowsOf(tota.config, path ? tota.shared?.[path]?.agreed : undefined);
  const known = [NONE, ...(usual ? [USUAL] : [])].includes(value) || all.some((w) => w.id === value);
  return (
    <Picker
      below
      label={label}
      value={known ? value : TOTAS[0].id}
      options={[
        ...(usual ? [{ value: USUAL, label: 'As the project', icon: <Folder size={14} />, note: 'What new tasks there start with' }] : []),
        ...all.map(optionOf),
        { value: NONE, label: 'None', icon: <Zap size={14} />, note: 'One agent, no review' },
      ]}
      onChange={onChange}
    />
  );
}

/** Unsent text and choices. Kept by the app, so every box shows the same draft and closing one loses nothing. */
export function useDrafts() {
  const [texts, setTexts] = useState<Record<string, string>>({});
  const [pictures, setPictures] = useState<Record<string, Picture[]>>({});
  const [options, setOptions] = useState({ /** ask, review, research, a workflow, or none. Unset: what the project starts with. */ kind: null as string | null, withLocal: null as boolean | null });
  /** What the task may do, by task id or kind of new task. Unset means the default. */
  const [access, setAccess] = useState<Record<string, Access | undefined>>({});
  /** Drafts being sent, by task id or `new`. */
  const [sending, setSending] = useState<Record<string, boolean>>({});
  const locks = useRef(new Set<string>());
  return { texts, setTexts, pictures, setPictures, options, setOptions, access, setAccess, sending, setSending, locks: locks.current };
}

/** The bar at the bottom: starts a task, or replies to the open one. */
export default function Composer({
  tota,
  run,
  project,
  parent,
  onStarted,
  drafts,
  slim,
}: {
  tota: Tota;
  run: Run | null;
  /** New tasks go here, and nowhere else. */
  project?: string | null;
  /** The task the new one belongs to. */
  parent?: string | null;
  onStarted: (id: string, queued: boolean) => void;
  /** One line until it is used, below a page that needs the room. */
  slim?: boolean;
  drafts: ReturnType<typeof useDrafts>;
}) {
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const choose = (change: Partial<typeof drafts.options>) => drafts.setOptions((o) => ({ ...o, ...change }));
  const key = run?.id ?? (parent ? `sub:${parent}` : project ? `new:${project}` : 'new');
  const text = drafts.texts[key] ?? '';
  const pictures = drafts.pictures[key] ?? [];
  const busy = !!drafts.sending[key];
  const fileRef = useRef<HTMLInputElement>(null);
  // Counts, as moving onto something inside the box also leaves the box.
  const [over, setOver] = useState(0);
  const setText = (v: string) => drafts.setTexts((d) => ({ ...d, [key]: v }));
  const ws = run || !project || tota.workspace?.path === project ? tota.workspace : null;
  const shared = ws ? tota.shared?.[ws.path]?.agreed : undefined;
  const flows = workflowsOf(tota.config, shared);
  const chosen = drafts.options.kind;
  // A workflow can be gone by now.
  const kind = chosen && (['ask', 'review', RESEARCH, NONE].includes(chosen) || flows.some((w) => w.id === chosen)) ? chosen : usualOf(tota.config, ws?.path, shared);
  const research = run ? !!run.research : kind === RESEARCH;
  const mode: Mode = kind === RESEARCH ? 'ask' : kind === 'ask' || kind === 'review' ? kind : 'code';
  const projects = tota.config?.recentWorkspaces ?? [];
  const blind = pictures.length > 0 && blindModel(tota, run, ws?.path);
  const setPictures = (change: (now: Picture[]) => Picture[]) => drafts.setPictures((d) => ({ ...d, [key]: change(d[key] ?? []) }));
  const opening = pictures.some((p) => !p.src);
  const add = (files: File[]) => {
    if (!files.length || busy || !ws?.exists) return;
    const room = MAX_PICTURES - pictures.length;
    if (files.length > room) tota.say(`A message takes up to ${MAX_PICTURES} pictures.`, true);
    // Each has its place at once. Sending waits until all are open.
    const added = files.slice(0, room).map((file) => ({ file, id: crypto.randomUUID(), name: file.name || 'Picture', src: '' }));
    setPictures((now) => [...now, ...added.map(({ id, name, src }) => ({ id, name, src }))]);
    for (const { file, id } of added)
      void readPicture(file).then(
        (src) => setPictures((now) => now.map((p) => (p.id === id ? { ...p, src } : p))),
        (e: Error) => {
          setPictures((now) => now.filter((p) => p.id !== id));
          tota.say(e.message, true);
        },
      );
    inputRef.current?.focus();
  };
  const closed = run?.outcome === 'discarded';
  const shelf = useRef<HTMLDivElement>(null);
  const [using, setUsing] = useState(false);
  useEffect(() => {
    if (!slim) return;
    // A click on a part that takes no focus counts too, so the focus alone doesn't tell.
    const look = (e: Event) => setUsing(!!shelf.current?.contains(e.target as Node));
    window.addEventListener('mousedown', look);
    window.addEventListener('focusin', look);
    return () => {
      window.removeEventListener('mousedown', look);
      window.removeEventListener('focusin', look);
    };
  }, [slim]);
  const small = slim && !using && !text && !pictures.length && !busy;
  // Only Code starts with edits on. A read-only task can be switched once it has finished.
  const canSwitch = !research && (!run || !isActive(run.status));
  // A task that edits already has its copy. How much it asks can change while it works.
  const edits = !!run && canEdit(run);
  const slot = run?.id ?? `${ws?.path}:${mode}`;
  const usual = (ws && tota.config?.workspaces[ws.path]?.access) || 'edit';
  const access = edits ? (run.autopilot ? 'auto' : run.noAsk ? 'free' : 'edit') : research ? 'read' : drafts.access[slot] ?? (!run && mode === 'code' ? usual : 'read');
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
  }, [text, key, small]);

  /** With `queue`, a new task waits until nothing else runs in its project. */
  const submit = async (queue = false) => {
    const prompt = text.trim() || (pictures.length ? ONLY_PICTURES : '');
    const sent = pictures.map((p) => p.src);
    if (!prompt || opening || drafts.locks.has(key)) return;
    drafts.locks.add(key);
    drafts.setSending((s) => ({ ...s, [key]: true }));
    const ok = await tota.attempt(async () => {
      if (run) {
        await api.send(run.id, prompt, copies ? { planFirst: access === 'plan', autopilot: access === 'auto', noAsk: access === 'auto' || access === 'free', includeUncommitted: canAddLocal && withLocal } : undefined, sent);
        return;
      }
      const started = await api.start({
        prompt,
        pictures: sent,
        mode,
        workspace: ws!.path,
        planFirst: access === 'plan',
        autopilot: access === 'auto',
        noAsk: access === 'auto' || access === 'free',
        canEdit: copies,
        includeUncommitted: canAddLocal && withLocal,
        parent: parent ?? undefined,
        research: research || undefined,
        flow: mode === 'code' && copies && kind !== NONE ? kind : undefined,
        queue,
      });
      if (queue) tota.say(`Added to the queue in ${baseName(ws!.path)}`);
      onStarted(started.id, queue);
    });
    if (ok) {
      setText('');
      setPictures(() => []);
      // Editing is never left on by accident where it is not the default.
      if (run || mode !== 'code') drafts.setAccess((a) => ({ ...a, [slot]: undefined }));
    }
    drafts.locks.delete(key);
    drafts.setSending((s) => ({ ...s, [key]: false }));
  };

  if (closed) return null;
  return (
    <div
      ref={shelf}
      className={`shelf ${over > 0 ? 'over' : ''} ${small ? 'slim' : ''}`}
      onDragEnter={(e) => e.dataTransfer.types.includes('Files') && setOver((n) => n + 1)}
      onDragLeave={(e) => e.dataTransfer.types.includes('Files') && setOver((n) => Math.max(0, n - 1))}
      onDrop={(e) => {
        setOver(0);
        const files = [...e.dataTransfer.files];
        if (!files.length) return;
        const images = files.filter((f) => f.type.startsWith('image/'));
        if (images.length < files.length) tota.say('Only pictures can be added to a message.', true);
        add(images);
      }}
    >
      <div className="composer">
        <Waiting pictures={pictures} disabled={busy} onRemove={(id) => setPictures((now) => now.filter((p) => p.id !== id))} />
        <textarea
          ref={inputRef}
          rows={1}
          value={text}
          disabled={!ws?.exists}
          readOnly={busy}
          aria-label={run ? 'Reply to this task' : 'New task'}
          placeholder={run ? (isActive(run.status) ? 'Steer this task…' : canEdit(run) ? 'Ask for a change or follow up…' : 'Ask a question…') : `${HINTS[research ? 'research' : mode]}${mode !== 'review' ? `${project ? ` in ${baseName(project)}` : ''}…` : ''}`}
          onChange={(e) => setText(e.target.value)}
          onPaste={(e) => {
            const images = picturesIn(e.clipboardData);
            if (!images.length) return;
            e.preventDefault();
            add(images);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void submit(!run && e.altKey);
            }
          }}
        />
        <div className="composer-bar">
          {!run && !small && (
            <Picker
              label="What it is"
              className="kind"
              value={kind}
              disabled={busy}
              options={[
                ...flows.map(optionOf),
                { value: NONE, label: 'Quick change', icon: <Zap size={14} />, note: 'One agent, no review. Faster and cheaper' },
                { value: 'review', label: 'Review', icon: <ModeIcon mode="review" bare />, note: 'Finds problems in a pull request or your changes' },
                { value: 'ask', label: 'Ask', icon: <ModeIcon mode="ask" bare />, note: 'Answers a question. Also about your day' },
                { value: RESEARCH, label: 'Research', icon: <ModeIcon mode="research" bare />, note: 'Compares ways, writes a design, ends with tasks to start' },
              ]}
              onChange={(kind) => choose({ kind })}
            />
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
          {run && access === 'read' && plansDay(run) && (
            <Picker
              label="Work from your day"
              className={`access ${run.noAsk ? 'free' : 'edit'}`}
              value={run.noAsk ? 'free' : 'edit'}
              disabled={busy}
              options={[
                { value: 'edit', label: 'Asks first', icon: <Hand size={14} />, note: 'You agree before it starts work from your day' },
                { value: 'free', label: 'Starts work', icon: <Rocket size={14} />, note: 'Starts up to 5 things from your day without asking' },
              ]}
              onChange={(a) => void tota.attempt(() => api.setAccess(run.id, a as 'edit' | 'free'))}
            />
          )}
          {blind && (
            <span className="blind" title="Choose another model in Settings, or for this project">
              <EyeOff size={13} />
              {blind} can’t see pictures
            </span>
          )}
          <input
            ref={fileRef}
            type="file"
            accept="image/*"
            multiple
            hidden
            onChange={(e) => {
              add([...(e.target.files ?? [])]);
              // So that the same file can be chosen again.
              e.target.value = '';
            }}
          />
          <button className="attach" aria-label="Add a picture" title="Add a picture. You can also paste or drop one" disabled={busy || !ws?.exists || pictures.length >= MAX_PICTURES} onClick={() => fileRef.current?.click()}>
            <ImagePlus size={16} />
          </button>
          {!run && !small && (
            <button className="enqueue" aria-label="Add to the queue" title={`Add to the queue: starts when nothing else runs in ${baseName(ws?.path ?? project ?? 'this project')} (${/Mac/.test(navigator.userAgent) ? '⌥' : 'Alt+'}Enter)`} disabled={(!text.trim() && !pictures.length) || opening || busy || !ws?.exists} onClick={() => void submit(true)}>
              <ListPlus size={16} />
            </button>
          )}
          <button className="send" aria-label="Send" disabled={(!text.trim() && !pictures.length) || opening || busy || !ws?.exists} onClick={() => void submit()}>
            <ArrowUp size={16} strokeWidth={2.4} />
          </button>
        </div>
      </div>
      {!small && <div className="shelf-foot">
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
      </div>}
    </div>
  );
}
