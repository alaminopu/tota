import React, { useLayoutEffect, useRef, useState } from 'react';
import { MessageSquare, Send } from 'lucide-react';
import { PROPOSALS } from '../lib/desk';
import type { Comments, Draft } from '../lib/comments';
import { plural } from '../lib/format';
import type { Proposal } from '../lib/types';
import { Md } from './ui';

/** A text box that grows with its text. */
function Grow({ value, onChange, ...rest }: { value: string; onChange: (text: string) => void } & Omit<React.TextareaHTMLAttributes<HTMLTextAreaElement>, 'value' | 'onChange'>) {
  const ref = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    const el = ref.current!;
    el.style.height = 'auto';
    el.style.height = `${Math.min(el.scrollHeight + 2, 420)}px`;
  }, [value]);
  return <textarea ref={ref} className="field" value={value} onChange={(e) => onChange(e.target.value)} {...rest} />;
}

/** Your comment under a line. `onAsk` hands the question to the agent instead. */
export default function LineComment({ draft: d, comments, onAsk }: { draft: Draft; comments: Comments; onAsk?: (d: Draft) => Promise<boolean> }) {
  const [asking, setAsking] = useState(false);
  const drop = () => comments.remove([d.id]);
  const done = () => (d.body.trim() ? comments.update(d, { open: false, was: undefined }) : drop());
  if (!d.open) {
    return (
      <div className="note-card mine">
        <span className="finding-icon">
          <MessageSquare size={14} />
        </span>
        <div className="note-text">
          <Md text={d.body} />
          <div className="note-foot">
            <span className="dim">Your comment, not posted yet</span>
            <button className="link-btn" onClick={() => comments.update(d, { open: true, was: d.body })}>
              Edit
            </button>
            <button className="link-btn" onClick={drop}>
              Delete
            </button>
          </div>
        </div>
      </div>
    );
  }
  return (
    <div className="note-card mine writing">
      <Grow
        // Not when you come back to one you left open: that would jump to it.
        autoFocus={!!d.was || Date.now() - parseInt(d.id) < 2000}
        rows={3}
        aria-label={`Comment on line ${d.line}`}
        placeholder={onAsk ? 'Write a comment, or a question for Tota' : 'Write a comment'}
        value={d.body}
        onChange={(body) => comments.update(d, { body })}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
            e.preventDefault();
            done();
          } else if (e.key === 'Escape' && !d.body.trim()) drop();
        }}
      />
      <div className="gate-actions">
        {onAsk && (
          <button
            className="btn ask-tota"
            disabled={!d.body.trim() || asking}
            title="Send this question to the agent. Nothing is posted"
            onClick={async () => {
              setAsking(true);
              if (await onAsk(d)) drop();
              else setAsking(false);
            }}
          >
            Ask Tota
          </button>
        )}
        <button className="btn" onClick={() => (d.was ? comments.update(d, { body: d.was, open: false, was: undefined }) : drop())}>
          Cancel
        </button>
        <button className="btn primary" disabled={!d.body.trim()} onClick={done}>
          Add comment
        </button>
      </div>
    </div>
  );
}

/** Posts every comment as one review, with a few words about the whole change if you like. */
export function ReviewBar({ comments, proposal, label, onPost, onShow }: { comments: Comments; proposal?: Proposal; label: string; /** `draft` is the proposal that `body` started from, `aside` one that is not wanted any more. */ onPost: (body: string, draft?: string, aside?: string) => Promise<boolean>; onShow: (d: Draft) => void }) {
  const [form, setForm] = useState(false);
  const [busy, setBusy] = useState(false);
  // Until you change it, the text is the agent's, which may still be on its way.
  const [mine, setMine] = useState<{ body: string; draft?: string } | null>(null);
  const body = mine?.body ?? proposal?.body ?? '';
  const draft = mine ? mine.draft : proposal?.id;
  // It was written while you were writing yours. Only one of them should go out.
  const late = proposal && draft !== proposal.id ? proposal : undefined;
  const n = comments.ready.length;
  if (n === 0) return null;
  return (
    <div className="decide">
      {form ? (
        <form
          className="pr-form"
          onSubmit={async (e) => {
            e.preventDefault();
            setBusy(true);
            if (await onPost(body, draft, late?.id)) {
              setForm(false);
              setMine(null);
            }
            setBusy(false);
          }}
        >
          <Grow rows={3} aria-label="About the whole change" placeholder="Something about the whole change (optional)" value={body} disabled={busy} onChange={(text) => setMine({ body: text, draft })} />
          {late && (
            <div className="dim">
              Tota has written a review too. Posting yours dismisses it.{' '}
              <button type="button" className="link-btn" disabled={busy} onClick={() => setMine({ body: [body.trim(), late.body].filter(Boolean).join('\n\n'), draft: late.id })}>
                Add its text to yours
              </button>
            </div>
          )}
          <div className="pr-form-foot">
            <span className="dim">Goes to {label} from your {label.startsWith('MR') ? 'GitLab' : 'GitHub'} account, as a comment. It does not approve anything.</span>
            <span className="btns">
              <button type="button" className="btn" disabled={busy} onClick={() => {
                setForm(false);
                setMine(null);
              }}>
                Cancel
              </button>
              <button className="btn primary" disabled={busy}>
                <Send size={13} />
                {busy ? 'Posting…' : `Post with ${plural(n, 'comment')}`}
              </button>
            </span>
          </div>
        </form>
      ) : (
        <>
          <button className="link-btn" onClick={() => onShow(comments.ready[0])}>
            {plural(n, 'comment')} not posted yet
          </button>
          <button
            className="btn primary"
            onClick={() => setForm(true)}
          >
            {PROPOSALS.pr_review.send}…
          </button>
        </>
      )}
    </div>
  );
}
