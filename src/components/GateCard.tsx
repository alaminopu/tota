import React, { useState } from 'react';
import { AlertTriangle, CalendarCheck, Check, CheckCheck, ChevronRight, CircleHelp, ClipboardList, Eye, FileDiff, FileWarning, Folder, Gauge, GitPullRequest, Pencil, Plug, Send, Split, Terminal, X } from 'lucide-react';
import type { Change, DeskItem, Gate, Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { argRows, askFor } from '../lib/asks';
import { plansDay, STARTS } from '../lib/plan';
import { KINDS } from '../lib/desk';
import { canEdit, plural } from '../lib/format';
import { languageOf } from '../lib/highlight';
import { AREAS, ChangeRows } from './ChangeCard';
import { Code } from './Code';
import Logo from './Logo';
import { Bit, Bits, Going, Lines, ProjectBit } from './marks';
import { Md } from './ui';

/** One decision the agent is waiting on. Used in Today and inside a task. */
export default function GateCard({ run, gate, tota }: { run: Run; gate: Gate; tota: Tota }) {
  const [note, setNote] = useState('');
  const [remember, setRemember] = useState(false);
  const [busy, setBusy] = useState(false);
  const p = gate.payload;

  const answer = async (response: Record<string, unknown>) => {
    setBusy(true);
    if (!(await tota.attempt(() => api.answer(run.id, gate.id, response)))) setBusy(false);
  };
  const feedback = note.trim() || undefined;

  const noteField = (placeholder: string) => (
    <input className="field" placeholder={placeholder} value={note} onChange={(e) => setNote(e.target.value)} />
  );
  /** What this task may do without asking from now on. */
  const kinds: string[] = Array.isArray(p.kinds) ? p.kinds : [];
  const always = p.auto && canEdit(run) ? (
    <button className="btn" disabled={busy} title="Edits and runs commands without asking. It still asks before anything reaches beyond its copy." onClick={() => void tota.attempt(() => api.setAccess(run.id, run.autopilot ? 'auto' : 'free'))}>
      <CheckCheck size={14} className="ink-sage" />
      Don’t ask again
    </button>
  ) : (
    <button className="btn" disabled={busy} title={kinds.length ? `Won’t ask again in this task: ${kinds.map((k) => k.replace(/^(cmd|path|look):/, '')).join(', ')}` : undefined} onClick={() => void answer({ approved: true, remember: true })}>
      <CheckCheck size={14} className="ink-sage" />
      {kinds.some((k) => /^(cmd|look):/.test(k)) ? 'Allow for this task' : 'Allow all like this'}
    </button>
  );
  const buttons = (yes: string, no: string, extra?: React.ReactNode) => (
    <div className="gate-actions">
      <button className="btn no" data-answer="no" disabled={busy} onClick={() => void answer({ approved: false, feedback })}>
        <X size={14} />
        {no}
      </button>
      {extra}
      <button className="btn yes" data-answer="yes" disabled={busy} onClick={() => void answer({ approved: true, feedback })}>
        <Check size={14} />
        {yes}
      </button>
    </div>
  );

  if (gate.kind === 'plan') {
    const steps = String(p.plan ?? '').match(/^\d+[.)] /gm)?.length ?? 0;
    return (
      <Shell tone="violet" icon={<ClipboardList size={16} />} title="Approve this plan?" sub={steps > 1 ? `${steps} steps` : undefined}>
        <div className="gate-doc">
          <Md text={String(p.plan ?? '')} />
        </div>
        {noteField('Notes or changes (optional)')}
        <div className="gate-actions">
          {feedback && (
            <label className="check" title="Requesting changes also saves this note as a rule in Settings, Workspace">
              <input type="checkbox" checked={remember} onChange={(e) => setRemember(e.target.checked)} />
              Make this a rule for this project
            </label>
          )}
          <button
            className="btn"
            data-answer="no"
            disabled={busy || !feedback}
            title={feedback ? undefined : 'Write what should change first'}
            onClick={() => {
              if (remember && feedback) {
                const rule = { id: `m-${Date.now()}`, rule: feedback, workspace: run.workspace, createdAt: Date.now() };
                void tota.updateConfig((c) => ({ memory: [...c.memory, rule] }));
              }
              void answer({ approved: false, feedback });
            }}
          >
            <Pencil size={13} />
            Request changes
          </button>
          <button className="btn yes" data-answer="yes" disabled={busy} onClick={() => void answer({ approved: true, feedback })}>
            <Check size={14} />
            Approve and start
          </button>
        </div>
      </Shell>
    );
  }

  if (gate.kind === 'question') {
    const options: string[] = Array.isArray(p.options) ? p.options : [];
    return (
      <Shell icon={<CircleHelp size={16} />} title={String(p.question ?? 'Question')}>
        {options.length > 0 && (
          <div className="gate-options">
            {options.map((o, i) => (
              <button key={o} className="btn" data-answer={i + 1} disabled={busy} onClick={() => void answer({ answer: o })}>
                {o}
              </button>
            ))}
          </div>
        )}
        <form
          className="gate-reply"
          onSubmit={(e) => {
            e.preventDefault();
            if (feedback) void answer({ answer: feedback });
          }}
        >
          {noteField(options.length ? 'Or write your own answer' : 'Your answer')}
          <button className="btn primary" disabled={busy || !feedback}>
            <Send size={13} />
            Send
          </button>
        </form>
      </Shell>
    );
  }

  if (gate.kind === 'command') {
    return (
      <Shell icon={<Terminal size={16} />} title="Allow this command?" sub={String(p.reason ?? '')}>
        <pre className="gate-code"><Code text={String(p.command ?? '')} language="bash" /></pre>
        {noteField('If you decline, say why (optional)')}
        {buttons(
          'Allow once',
          'Decline',
          always,
        )}
      </Shell>
    );
  }

  if (gate.kind === 'tool') {
    const preset = tota.integrations.find((s) => s.name === p.server)?.preset;
    return (
      <Shell icon={preset ? <Logo id={preset} name={String(p.server)} size={22} /> : <Plug size={16} />} title={askFor(String(p.server), String(p.tool), p.arguments)} sub={String(p.reason ?? '')}>
        <dl className="args">
          {argRows(p.arguments).map((a) => (
            <div key={a.name}>
              <dt>{a.name}</dt>
              <dd>{a.code ? <Code text={a.value} language="json" /> : a.value}</dd>
            </div>
          ))}
        </dl>
        <details className="exact">
          <summary>
            <ChevronRight size={12} aria-hidden />
            Exact call: <code>{String(p.tool)}</code>
          </summary>
          <pre className="gate-code"><Code text={JSON.stringify(p.arguments ?? {}, null, 2)} language="json" /></pre>
        </details>
        {noteField('If you decline, say why (optional)')}
        {buttons(
          'Allow once',
          'Decline',
          !p.once && (
            <button className="btn" disabled={busy} title={`Any later use of ${p.tool} in this task won’t ask`} onClick={() => void answer({ approved: true, remember: true })}>
              <CheckCheck size={14} className="ink-sage" />
              Allow for this task
            </button>
          ),
        )}
      </Shell>
    );
  }

  if (gate.kind === 'path') {
    return (
      <Shell tone="coral" icon={<FileWarning size={16} />} title={`Allow editing ${p.path}?`} sub="Sensitive file">
        {p.preview && <pre className="gate-code"><Code text={String(p.preview)} language={p.tool === 'edit' ? 'json' : languageOf(String(p.path))} /></pre>}
        {noteField('If you decline, say why (optional)')}
        {buttons(
          'Allow once',
          'Decline',
          always,
        )}
      </Shell>
    );
  }

  if (gate.kind === 'thread') {
    const send = p.op === 'send';
    return (
      <Shell tone="violet" icon={<Split size={16} />} title={send ? `Send this to “${p.title}”?` : p.elsewhere ? `Start a thread in ${p.project}?` : 'Start a sub-thread?'}>
        <Bits>
          <Bit icon={Folder} name="Project">{String(p.project)}</Bit>
          {!send && <Bit icon={p.mode === 'code' ? Pencil : Eye} tone={p.mode === 'code' ? 'blue' : ''} name="What it may do">{p.mode === 'code' ? 'Edits in its own copy' : 'Only reads'}</Bit>}
        </Bits>
        <div className="gate-doc">
          {!send && <strong>{String(p.title)}</strong>}
          <Md text={String(p.message ?? '')} />
        </div>
        {noteField('If you decline, say why (optional)')}
        {buttons(send ? 'Send' : 'Start', 'Decline', (p.auto || kinds.length > 0) && always)}
      </Shell>
    );
  }

  if (gate.kind === 'day') {
    const items = (Array.isArray(p.items) ? p.items : []) as Pick<DeskItem, 'key' | 'kind' | 'title' | 'source' | 'workspace'>[];
    return (
      <Shell tone="blue" icon={<CalendarCheck size={16} />} title={items.length === 1 ? 'Let Tota work on this?' : `Let Tota work on these ${items.length}?`}>
        <div className="day-starts">
          {items.map((i) => (
            <div key={i.key}>
              <Logo id={i.source.kind} name={i.source.kind} size={26} />
              <span className="desk-main">
                <span className="run-title">{i.title}</span>
                <Bits className="run-meta">
                  <Bit name="Where it is from">{i.source.label}</Bit>
                  <ProjectBit path={i.workspace} />
                </Bits>
              </span>
              <span className="dim">{KINDS.find((k) => k.kind === i.kind)?.action}</span>
            </div>
          ))}
        </div>
        {noteField('If you decline, say why (optional)')}
        {buttons(
          'Start',
          'Decline',
          plansDay(run) && !run.noAsk && (run.dayStarted ?? 0) + items.length <= STARTS && (
            <button className="btn" disabled={busy} title="Starts these, and up to 5 things in all, without asking in this task" onClick={() => void tota.attempt(() => api.setAccess(run.id, 'free'))}>
              <CheckCheck size={14} className="ink-sage" />
              Don’t ask again
            </button>
          ),
        )}
      </Shell>
    );
  }

  if (gate.kind === 'setting') {
    const c = p as Change;
    const { icon: Icon, tone } = AREAS[c.area] ?? AREAS.settings;
    const ask = { settings: 'Change this?', routine: c.op === 'remove' ? 'Remove this routine?' : c.op === 'add' ? 'Add this routine?' : 'Change this routine?', rule: c.op === 'remove' ? 'Forget this rule?' : c.op === 'add' ? 'Remember this for later tasks?' : 'Change this rule?' }[c.area];
    return (
      <Shell tone={tone || undefined} icon={<Icon size={16} />} title={ask} sub={c.title || undefined}>
        <ChangeRows c={c} />
        {noteField('If you decline, say why (optional)')}
        {buttons(c.op === 'remove' ? 'Remove' : c.op === 'add' ? 'Add' : 'Change', 'Decline')}
      </Shell>
    );
  }

  if (gate.kind === 'pr') return <PrGate run={run} p={p} busy={busy} answer={answer} />;

  if (gate.kind === 'steps') {
    return (
      <Shell icon={<Gauge size={16} />} title="Keep going?" sub={`This task has taken ${p.steps} steps, which is your limit.`}>
        {buttons('Keep going', 'Stop here')}
      </Shell>
    );
  }

  // Dialogs from the user's own pi extensions.
  const title = String(p.title ?? 'Input needed');
  if (gate.kind === 'select') {
    return (
      <Shell icon={<CircleHelp size={16} />} title={title}>
        <div className="gate-options">
          {(p.options ?? []).map((o: string, i: number) => (
            <button key={o} className="btn" data-answer={i + 1} disabled={busy} onClick={() => void answer({ value: o })}>
              {o}
            </button>
          ))}
          <button className="btn" data-answer="no" disabled={busy} onClick={() => void answer({ cancelled: true })}>
            Cancel
          </button>
        </div>
      </Shell>
    );
  }
  if (gate.kind === 'confirm') {
    return (
      <Shell icon={<CircleHelp size={16} />} title={title} sub={String(p.message ?? '')}>
        <div className="gate-actions">
          <button className="btn" data-answer="no" disabled={busy} onClick={() => void answer({ confirmed: false })}>
            No
          </button>
          <button className="btn primary" data-answer="yes" disabled={busy} onClick={() => void answer({ confirmed: true })}>
            Yes
          </button>
        </div>
      </Shell>
    );
  }
  return (
    <Shell icon={<CircleHelp size={16} />} title={title}>
      {noteField(String(p.placeholder ?? ''))}
      <div className="gate-actions">
        <button className="btn" data-answer="no" disabled={busy} onClick={() => void answer({ cancelled: true })}>
          Cancel
        </button>
        <button className="btn primary" disabled={busy} onClick={() => void answer({ value: note })}>
          Send
        </button>
      </div>
    </Shell>
  );
}

/** The agent was asked for a pull request. This is all that would go out. */
function PrGate({ run, p, busy, answer }: { run: Run; p: Gate['payload']; busy: boolean; answer: (r: Record<string, unknown>) => Promise<void> }) {
  const [title, setTitle] = useState(String(p.title ?? ''));
  const [draft, setDraft] = useState(!!p.draft);
  const [note, setNote] = useState('');
  const warnings: string[] = Array.isArray(p.warnings) ? p.warnings : [];
  return (
    <Shell tone="sage" icon={<GitPullRequest size={16} />} title={p.update ? 'Update the pull request?' : 'Open this pull request?'}>
      <input className="field" aria-label={p.update ? 'Commit message' : 'Pull request title'} value={title} disabled={busy} onChange={(e) => setTitle(e.target.value)} />
      {p.body && (
        <div className="gate-doc">
          <Md text={String(p.body)} />
        </div>
      )}
      <Bits>
        {p.files > 0 && <Bit icon={FileDiff} tone="blue" name="Changed files">{plural(Number(p.files), 'changed file')}</Bit>}
        {p.files > 0 && <Lines add={Number(p.additions)} del={Number(p.deletions)} />}
      </Bits>
      {!p.update && <Going to={{ base: String(p.base), commits: Array.isArray(p.commits) ? p.commits : [] }} from={run.baseBranch} />}
      {[...(p.uncommitted ? ['It also includes the uncommitted edits you started from.'] : []), ...warnings].map((w) => (
        <div key={w} className="warn">
          <AlertTriangle size={14} />
          {w}
        </div>
      ))}
      <input className="field" placeholder="If you decline, say what to change (optional)" value={note} disabled={busy} onChange={(e) => setNote(e.target.value)} />
      <div className="gate-actions">
        {!p.update && (
          <label className="check">
            <input type="checkbox" checked={draft} onChange={(e) => setDraft(e.target.checked)} />
            Draft
          </label>
        )}
        <button className="btn no" data-answer="no" disabled={busy} onClick={() => void answer({ approved: false, feedback: note.trim() || undefined })}>
          <X size={14} />
          Not yet
        </button>
        <button className="btn yes" data-answer="yes" disabled={busy || !title.trim()} onClick={() => void answer({ approved: true, title: title.trim(), draft })}>
          <Check size={14} />
          {busy ? 'Pushing…' : p.update ? 'Push update' : `Open${draft ? ' draft' : ''}`}
        </button>
      </div>
    </Shell>
  );
}

function Shell({
  icon,
  tone = 'amber',
  title,
  sub,
  children,
}: {
  icon: React.ReactNode;
  tone?: 'amber' | 'violet' | 'coral' | 'sage' | 'blue';
  title: string;
  sub?: string;
  children: React.ReactNode;
}) {
  return (
    <div className="gate">
      <div className="gate-head">
        <span className={`gate-icon tone-${tone}`}>{icon}</span>
        <div className="gate-title">{title}</div>
        {sub && <div className="gate-sub">{sub}</div>}
      </div>
      <div className="gate-body">{children}</div>
    </div>
  );
}
