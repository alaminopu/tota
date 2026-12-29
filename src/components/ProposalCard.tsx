import React, { useLayoutEffect, useRef, useState } from 'react';
import { CircleCheck, ExternalLink, Hourglass, Pencil, Send, X } from 'lucide-react';
import type { Proposal, Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { PROPOSALS } from '../lib/desk';
import { plural } from '../lib/format';
import Logo from './Logo';
import { Act, Bit } from './marks';
import { openLink } from './ui';

const SERVICE = { slack_reply: 'slack', linear_issue: 'linear', linear_comment: 'linear', jira_issue: 'jira', jira_comment: 'jira', github_issue: 'github', gitlab_issue: 'gitlab', sentry_comment: 'sentry', pr_review: 'github' };

/** Something the task wrote for you to send. You can change every word first. */
const serviceOf = (p: Proposal, run: Run) => (p.kind === 'pr_review' && run.source?.kind === 'gitlab' ? 'gitlab' : SERVICE[p.kind]);

export default function ProposalCard({ run, proposal: p, tota, children, comments = 0, onPost }: { run: Run; proposal: Proposal; tota: Tota; children?: React.ReactNode; /** Comments on the code that go along. */ comments?: number; onPost?: (body: string) => Promise<boolean> }) {
  const [title, setTitle] = useState(p.title);
  const [body, setBody] = useState(p.body);
  const [editing, setEditing] = useState(!children);
  const [busy, setBusy] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  const names = PROPOSALS[p.kind];
  const issue = p.kind.endsWith('_issue');

  useLayoutEffect(() => {
    const el = area.current;
    if (!el) return;
    el.style.height = 'auto';
    el.style.height = `${Math.min(el.scrollHeight + 2, 420)}px`;
  }, [body, editing]);

  if (p.state !== 'ready') {
    if (p.state !== 'sent') return null;
    return (
      <div className="line boxed">
        <span className="line-left">
          <Logo id={serviceOf(p, run)} name={serviceOf(p, run)} size={20} />
          <CircleCheck size={15} className="ink-sage" />
          <strong>{names.sent}</strong>
          <span className="dim">{p.target}</span>
        </span>
        {p.url && (
          <Act icon={ExternalLink} name="Open" onClick={() => openLink(p.url)} />
        )}
      </div>
    );
  }

  const act = async (fn: () => Promise<unknown>, done?: string) => {
    setBusy(true);
    await tota.attempt(fn, done);
    setBusy(false);
  };
  return (
    <div className="gate proposal">
      <div className="gate-head">
        <Logo id={serviceOf(p, run)} name={serviceOf(p, run)} size={22} />
        <div className="gate-title">
          {names.name} {p.target}
        </div>
        <span className="gate-sub"><Bit icon={Hourglass} tone="amber" name="Not sent yet" /></span>
      </div>
      <div className="gate-body">
        {children}
        {editing && (
          <>
            {issue && <input className="field" aria-label="Title" value={title} disabled={busy} onChange={(e) => setTitle(e.target.value)} />}
            <textarea ref={area} className="field" aria-label="Text" value={body} disabled={busy} onChange={(e) => setBody(e.target.value)} />
          </>
        )}
        {comments > 0 && <div className="dim">Your {plural(comments, 'comment')} on the code {comments === 1 ? 'goes' : 'go'} with it.</div>}
        {p.error && <div className="minus">{p.error}</div>}
        <div className="gate-actions">
          <Act icon={X} tone="coral" name="Dismiss" data-answer="no" disabled={busy} onClick={() => void act(() => api.dismissProposal(run.id, p.id))} />
          {!editing && <Act icon={Pencil} name="Edit the text" onClick={() => setEditing(true)} />}
          <button className="btn primary" data-answer="yes" disabled={busy || (!body.trim() && !onPost) || (issue && !title.trim())} onClick={() => void (onPost ? act(() => onPost(body)) : act(() => api.sendProposal(run.id, p.id, title, body), names.sent))}>
            <Send size={13} />
            {busy ? 'Sending…' : names.send}
          </button>
        </div>
      </div>
    </div>
  );
}
