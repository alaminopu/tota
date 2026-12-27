import React, { useRef, useState } from 'react';
import { Check, ExternalLink, Inbox, RefreshCw, Undo2 } from 'lucide-react';
import type { Inbox as Feeds, Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { listed, plural, timeAgo } from '../lib/format';
import { dismissItems, findTask, inboxOf, isPull, restoreItem, type Item, otherHost } from '../lib/inbox';
import { isPr } from '../lib/pr';
import Logo from './Logo';
import { useWhose, WhosePicker } from './Whose';
import type { PrPageOf } from './PullRequest';
import { Empty, leave, openLink, Reveal, StatusTag } from './ui';

type InboxSource = keyof Feeds;
const NAMES: Record<InboxSource, string> = { linear: 'Linear', jira: 'Jira', sentry: 'Sentry', github: 'GitHub', gitlab: 'GitLab', slack: 'Slack' };
const GIVES: Record<InboxSource, string> = { linear: 'Linear issues', jira: 'Jira issues', sentry: 'Sentry errors', github: 'pull requests', gitlab: 'merge requests', slack: 'channel messages' };
const SOURCES = Object.keys(NAMES) as InboxSource[];
const PAGE = 20;

export default function InboxView({ tota, onStarted, onSettings, onPr }: { onPr: (pr: PrPageOf) => void; tota: Tota; onStarted: (id: string) => void; onSettings: (source: InboxSource) => void }) {
  const { inbox, workspace: ws, runs } = tota;
  const dismissed = tota.config?.inboxDismissed ?? {};
  const [only, setOnly] = useState<InboxSource | null>(null);
  const [limit, setLimit] = useState(PAGE);
  const [showDismissed, setShowDismissed] = useState(false);

  const connected = SOURCES.filter((s) => inbox?.[s].configured);
  const other = otherHost(ws?.remoteUrl);
  const missing = SOURCES.filter((s) => inbox && !inbox[s].configured && s !== other);
  const filter = only && connected.includes(only) ? only : null;
  const taskFor = (i: Item) => findTask(i, runs, ws?.path);
  const sorted = (of: InboxSource | null) => (inbox ? inboxOf(inbox, tota.config!.desk.projects, ws!.path, runs, dismissed, of) : { todo: [], handed: [], dismissed: [] });
  // Only pull requests say whose they are, so this comes with GitHub's own list.
  const [whose, setWhose] = useWhose('inbox');
  const from = filter ?? (connected.length === 1 ? connected[0] : null);
  const prs = (from === 'github' || from === 'gitlab') && !!inbox?.[from].account;
  const fits = (i: Item) => !prs || whose === 'all' || !!i.mine === (whose === 'mine');
  const shown = sorted(filter);
  const [todo, handed, put] = [shown.todo.filter(fits), shown.handed.filter(fits), shown.dismissed.filter(fits)];
  const open = sorted(null).todo;

  const start = (i: Item) => void tota.attempt(async () => onStarted((await api.start({ ...i.request, workspace: ws!.path })).id));
  const list = useRef<HTMLDivElement>(null);
  const dismiss = (items: Item[], rows: HTMLElement[]) =>
    void leave(rows, () => tota.updateConfig((c) => ({ inboxDismissed: dismissItems(c.inboxDismissed, items) })));
  const restore = (i: Item) => void tota.updateConfig((c) => ({ inboxDismissed: restoreItem(c.inboxDismissed, i) }));
  const row = (i: Item, away = false) => (
    <Row key={i.key} item={i} task={taskFor(i)} away={away} tota={tota} onOpen={onStarted} onStart={() => start(i)} onRead={isPr(i.url) ? () => onPr({ url: i.url!, workspace: ws!.path, title: i.title, label: `PR ${i.details[0]}`, start: () => api.start({ ...i.request, workspace: ws!.path }) }) : undefined} onDismiss={(el) => dismiss([i], [el])} onRestore={() => restore(i)} />
  );

  return (
    <section>
      <header className="tab-head">
        <p>Issues, pull requests and messages you can hand to an agent.</p>
        {connected.length > 0 && (
          <button className="btn" disabled={tota.inboxLoading} onClick={() => void tota.attempt(tota.refreshInbox)}>
            <RefreshCw size={13} className={tota.inboxLoading ? 'spin' : ''} />
            Refresh
          </button>
        )}
      </header>

      {!inbox ? (
        <div className="line dim">Loading…</div>
      ) : connected.length === 0 ? (
        <Empty icon={<Inbox size={20} className="nav-inbox" />} title="Bring your work here">
          <p>Connect a tool, and its issues, pull requests and messages show up here, ready to hand to an agent.</p>
          <div className="btns center">
            {missing.map((s) => (
              <ConnectButton key={s} source={s} onClick={() => onSettings(s)} />
            ))}
          </div>
        </Empty>
      ) : (
        <>
          {connected.length > 1 && (
            <div className="chips" role="group" aria-label="Show">
              <button aria-pressed={!filter} onClick={() => setOnly(null)}>
                All <span>{open.length}</span>
              </button>
              {connected.map((s) => (
                <button key={s} aria-pressed={filter === s} onClick={() => setOnly(s)}>
                  <Logo id={s} name={s} size={16} />
                  {NAMES[s]} <span>{open.filter((i) => i.source === s).length}</span>
                </button>
              ))}
            </div>
          )}

          {connected
            .filter((s) => inbox[s].error && (!filter || filter === s))
            .map((s) => (
              <div className="line" key={s}>
                <span className="minus">
                  {NAMES[s]}: {inbox[s].error}
                </span>
                <button className="btn" onClick={() => onSettings(s)}>
                  Fix
                </button>
              </div>
            ))}

          <div className="group" ref={list}>
            <div className="group-head">
              <h2>To do</h2>
              <span className="head-tools">
              {prs && <WhosePicker label="Whose pull requests" value={whose} onChange={setWhose} />}
              {todo.length > 1 && (
                <button className="link-btn" onClick={() => dismiss(todo, [...(list.current?.querySelectorAll<HTMLElement>('.feed-item') ?? [])])}>
                  Dismiss all
                </button>
              )}
              </span>
            </div>
            {todo.length === 0 ? (
              <div className="line dim">
                <span>
                  <Check size={14} /> Nothing new{filter ? ` from ${NAMES[filter]}` : ''}{prs && whose !== 'all' ? (whose === 'mine' ? ' that you opened' : ' from your team') : ''}.
                </span>
              </div>
            ) : (
              todo.slice(0, limit).map((i) => row(i))
            )}
            {todo.length > limit && (
              <button className="show-more" onClick={() => setLimit(limit + PAGE)}>
                Show {plural(Math.min(PAGE, todo.length - limit), 'more item')}
              </button>
            )}
          </div>

          {handed.length > 0 && (
            <div className="group">
              <h2>Handed off</h2>
              {handed.map((i) => row(i))}
            </div>
          )}

          {put.length > 0 && (
            <div className="group">
              <button className="show-more" aria-expanded={showDismissed} onClick={() => setShowDismissed(!showDismissed)}>
                {showDismissed ? 'Hide' : 'Show'} {plural(put.length, 'dismissed item')}
              </button>
              <Reveal open={showDismissed}>{put.map((i) => row(i, true))}</Reveal>
            </div>
          )}

          {missing.length > 0 && (
            <div className="connect-more">
              <span>Also bring in {listed(missing.map((s) => GIVES[s]))}</span>
              {missing.map((s) => (
                <ConnectButton key={s} source={s} onClick={() => onSettings(s)} />
              ))}
            </div>
          )}
        </>
      )}
    </section>
  );
}

function ConnectButton({ source, onClick }: { source: InboxSource; onClick: () => void }) {
  return (
    <button className="btn" onClick={onClick}>
      <Logo id={source} name={source} size={18} />
      Connect {NAMES[source]}
    </button>
  );
}

function Row({
  item: i,
  task,
  away,
  tota,
  onOpen,
  onStart,
  onRead,
  onDismiss,
  onRestore,
}: {
  item: Item;
  task?: Run;
  away: boolean;
  tota: Tota;
  onOpen: (id: string) => void;
  onStart: () => void;
  onRead?: () => void;
  onDismiss: (row: HTMLElement) => void;
  onRestore: () => void;
}) {
  const [reply, setReply] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const m = i.slack;
  const box = useRef<HTMLDivElement>(null);
  return (
    <div className="feed-item" ref={box}>
      <div className="feed-row">
        <Logo id={i.source} name={i.source} />
        <span className="feed-main">
          {onRead ? (
            <button className="feed-title" title="Read the changes" onClick={onRead}>
              {i.title}
            </button>
          ) : (
            <span className={`feed-title ${m ? 'wrap' : ''}`}>{i.title}</span>
          )}
          <span className="feed-sub">
            {[...i.details, i.at > 0 && timeAgo(i.at)].filter(Boolean).join(' · ')}
            {i.failed && <span className="minus"> · checks failed</span>}
          </span>
        </span>
        {task && <StatusTag run={task} />}
        <span className="btns">
          {i.url && (
            <button className="btn icon" aria-label={`Open ${i.title} in ${NAMES[i.source]}`} title={`Open in ${NAMES[i.source]}`} onClick={() => openLink(i.url!)}>
              <ExternalLink size={14} />
            </button>
          )}
          {m && !away && (
            <button className="btn" onClick={() => setReply(reply === null ? '' : null)}>
              Reply
            </button>
          )}
          {task ? (
            <button className="btn" onClick={() => onOpen(task.id)}>
              View task
            </button>
          ) : away ? (
            <button className="btn" onClick={onRestore}>
              <Undo2 size={13} />
              Put back
            </button>
          ) : (
            <>
              <button className="btn" onClick={onStart}>
                {i.action}
              </button>
              <button className="btn icon" aria-label={`Dismiss ${i.title}`} title={m ? 'Dismiss' : 'Dismiss. It comes back if there is new activity'} onClick={() => onDismiss(box.current!)}>
                <Check size={14} />
              </button>
            </>
          )}
          {task && isPull(i.source) && (
            <button className="btn" onClick={onStart}>
              Review again
            </button>
          )}
        </span>
      </div>
      {m && reply !== null && (
        <form
          className="gate-reply indent"
          onSubmit={async (e) => {
            e.preventDefault();
            setBusy(true);
            if (await tota.attempt(() => api.slackReply(m.channelId, m.ts, reply), `Replied in #${m.channel}`)) setReply(null);
            setBusy(false);
          }}
        >
          <input className="field" autoFocus placeholder={`Reply in thread in #${m.channel}`} value={reply} onChange={(e) => setReply(e.target.value)} />
          <button className="btn primary" disabled={busy || !reply.trim()}>
            Send
          </button>
        </form>
      )}
    </div>
  );
}
