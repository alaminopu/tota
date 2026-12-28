import React, { useRef, useState } from 'react';
import { AtSign,
  ArrowRight, Check, CheckCheck, CircleDashed, CircleDot, CircleX, ClipboardList, Clock, ExternalLink, GitBranch, GitPullRequestDraft, Hash, Inbox, Layers, MessageSquareReply, MessagesSquare, RefreshCw, Rocket, RotateCw, SearchCheck, Send, Tag, Telescope, Undo2, User, Wrench, type LucideIcon,
} from 'lucide-react';
import type { Inbox as Feeds, Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { linkOf } from '../lib/connect';
import { agoShort, fullTime, listed, plural } from '../lib/format';
import { dismissItems, findTask, inboxOf, isPull, restoreItem, type Detail, type Item, otherHost, placeOf } from '../lib/inbox';
import { isPr } from '../lib/pr';
import Logo from './Logo';
import { Act, Bit, Bits, Head, type Tone } from './marks';
import { Rich, useWhose, WhosePicker } from './Whose';
import type { PrPageOf } from './PullRequest';
import { Empty, leave, openLink, Reveal, StatusTag } from './ui';

type InboxSource = keyof Feeds;
const NAMES: Record<InboxSource, string> = { linear: 'Linear', jira: 'Jira', sentry: 'Sentry', github: 'GitHub', gitlab: 'GitLab', slack: 'Slack' };
const GIVES: Record<InboxSource, string> = { linear: 'Linear issues', jira: 'Jira issues', sentry: 'Sentry errors', github: 'pull requests', gitlab: 'merge requests', slack: 'Slack messages' };
const FACTS: Record<Detail['is'], [LucideIcon | undefined, string]> = {
  id: [undefined, 'Number'], state: [CircleDashed, 'State'], person: [User, 'Person'], label: [Tag, 'Label'], branch: [GitBranch, 'Branch'], draft: [GitPullRequestDraft, 'Draft'], channel: [Hash, 'Channel'], direct: [MessagesSquare, 'Conversation'], thread: [MessageSquareReply, 'In a thread you wrote in'],
};
/** What handing it over does. */
const PLAN = { icon: ClipboardList, tone: 'amber' as Tone };
const REVIEW = { icon: SearchCheck, tone: 'sage' as Tone };
const GO: Record<InboxSource, { icon: LucideIcon; tone: Tone }> = { linear: PLAN, jira: PLAN, sentry: { icon: Wrench, tone: 'coral' }, github: REVIEW, gitlab: REVIEW, slack: { icon: Telescope, tone: 'violet' } };
const SOURCES = Object.keys(NAMES) as InboxSource[];
const PAGE = 20;

export default function InboxView({ tota, onStarted, onSettings, onPr }: { onPr: (pr: PrPageOf) => void; tota: Tota; onStarted: (id: string) => void; onSettings: (source: InboxSource) => void }) {
  const { inbox, workspace: ws, runs } = tota;
  const dismissed = tota.config?.inboxDismissed ?? {};
  const [only, setOnly] = useState<InboxSource | null>(null);
  const [limit, setLimit] = useState(PAGE);
  const [showDismissed, setShowDismissed] = useState(false);

  const connected = SOURCES.filter((s) => linkOf(s, tota) === 'on');
  const other = otherHost(ws?.remoteUrl);
  const missing = SOURCES.filter((s) => inbox && linkOf(s, tota) !== 'on' && s !== other);
  const nameless = connected.includes('slack') && !tota.config?.desk.slackUser && (!only || only === 'slack');
  const filter = only && connected.includes(only) ? only : null;
  const taskFor = (i: Item) => findTask(i, runs, ws?.path);
  const sorted = (of: InboxSource | null) => (inbox ? inboxOf(inbox, tota.config!.desk.projects, ws!.path, runs, dismissed, of) : { todo: [], handed: [], dismissed: [] });
  // Only pull requests say whose they are, so this comes with their own list.
  const [whose, setWhose] = useWhose('inbox');
  const from = filter ?? (connected.length === 1 ? connected[0] : null);
  const prs = (from === 'github' || from === 'gitlab') && !!inbox?.[from].account;
  const fits = (i: Item) => !prs || whose === 'all' || !!(whose === 'mine' ? i.mine : i.team);
  const shown = sorted(filter);
  const [todo, handed, put] = [shown.todo.filter(fits), shown.handed.filter(fits), shown.dismissed.filter(fits)];
  const open = sorted(null).todo;

  const start = (i: Item) => void tota.attempt(async () => onStarted((await api.start({ ...i.request, workspace: ws!.path })).id));
  const list = useRef<HTMLDivElement>(null);
  const dismiss = (items: Item[], rows: HTMLElement[]) =>
    void leave(rows, () => tota.updateConfig((c) => ({ inboxDismissed: dismissItems(c.inboxDismissed, items) })));
  const restore = (i: Item) => void tota.updateConfig((c) => ({ inboxDismissed: restoreItem(c.inboxDismissed, i) }));
  const row = (i: Item, away = false) => (
    <Row key={i.key} item={i} task={taskFor(i)} away={away} tota={tota} onOpen={onStarted} onStart={() => start(i)} onRead={isPr(i.url) ? () => onPr({ url: i.url!, workspace: ws!.path, title: i.title, label: `PR ${i.details[0].text}`, start: () => api.start({ ...i.request, workspace: ws!.path }) }) : undefined} onDismiss={(el) => dismiss([i], [el])} onRestore={() => restore(i)} />
  );

  return (
    <section>
      <header className="tab-head">
        <p>Hand any of it to an agent.</p>
        {connected.length > 0 && <Act icon={RefreshCw} spin={tota.inboxLoading} name="Refresh" disabled={tota.inboxLoading} onClick={() => void tota.attempt(tota.refreshInbox)} />}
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
                <Layers size={14} />
                All <span>{open.length}</span>
              </button>
              {connected.map((s) => (
                <button key={s} aria-pressed={filter === s} aria-label={`${NAMES[s]}, ${open.filter((i) => i.source === s).length}`} title={NAMES[s]} onClick={() => setOnly(s)}>
                  <Logo id={s} name={s} size={16} />
                  {filter === s && NAMES[s]} <span>{open.filter((i) => i.source === s).length}</span>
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

          {!nameless && !!inbox.slack.note && (!only || only === 'slack') && (!filter || filter === 'slack') && (
            <div className="line">
              <span>{/permission/.test(inbox.slack.note!) ? 'Your Slack app needs a few more permissions to show direct messages.' : `Direct messages could not be read. ${inbox.slack.note}`}</span>
              <button className="btn" onClick={() => onSettings('slack')}>
                Fix
              </button>
            </div>
          )}

          {nameless && (
            <div className="line">
              <span>Slack messages for you show here once Tota knows who you are.</span>
              <button className="btn" onClick={() => onSettings('slack')}>
                <AtSign size={14} />
                Choose your name
              </button>
            </div>
          )}

          <div className="group" ref={list}>
            <div className="group-head">
              <Head icon={CircleDot} tone="amber" count={todo.length}>To do</Head>
              <span className="head-tools">
              {prs && <WhosePicker label="Whose pull requests" value={whose} onChange={setWhose} />}
              {todo.length > 1 && (
                <button className="link-btn" onClick={() => dismiss(todo, [...(list.current?.querySelectorAll<HTMLElement>('.feed-item') ?? [])])}>
                  <CheckCheck size={14} />
                  Dismiss all
                </button>
              )}
              </span>
            </div>
            {prs && whose === 'team' && todo.length > 0 && inbox[from!].teamNote && <div className="line dim"><span><Rich text={inbox[from!].teamNote!} /></span></div>}
            {todo.length === 0 ? (
              <div className="line dim">
                <span>
                  {prs && whose === 'team' && inbox[from!].teamNote ? <Rich text={inbox[from!].teamNote!} /> : <><Check size={14} /> Nothing new{filter === 'slack' ? ' for you' : filter ? ` from ${NAMES[filter]}` : ''}{prs && whose !== 'all' ? (whose === 'mine' ? ' that you opened' : ' from your team') : ''}.</>}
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
              <Head icon={Rocket} tone="blue" count={handed.length}>Handed off</Head>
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
          <Bits className="feed-sub">
            {i.details.map((d) => (
              <Bit key={`${d.is}${d.text}`} icon={FACTS[d.is][0]} name={FACTS[d.is][1]}>{d.is === 'draft' ? undefined : d.text}</Bit>
            ))}
            {i.failed && <Bit icon={CircleX} tone="coral" name="Checks failed" />}
            {i.at > 0 && <Bit icon={Clock} name={fullTime(i.at)}>{agoShort(i.at)}</Bit>}
          </Bits>
        </span>
        {task && <StatusTag run={task} />}
        <span className="btns">
          {i.url && (
            <Act icon={ExternalLink} name={`Open in ${NAMES[i.source]}`} aria-label={`Open ${i.title} in ${NAMES[i.source]}`} onClick={() => openLink(i.url!)} />
          )}
          {m && !away && (
            <Act icon={MessageSquareReply} name="Reply yourself" aria-expanded={reply !== null} onClick={() => setReply(reply === null ? '' : null)} />
          )}
          {task ? (
            <Act icon={ArrowRight} name="Open the task" onClick={() => onOpen(task.id)} />
          ) : away ? (
            <Act icon={Undo2} name="Put back" onClick={onRestore} />
          ) : (
            <>
              <Act icon={GO[i.source].icon} tone={GO[i.source].tone} name={i.action} onClick={onStart} />
              <Act icon={Check} className="dismiss" name={m ? 'Dismiss' : 'Dismiss. It comes back if there is new activity'} aria-label={`Dismiss ${i.title}`} onClick={() => onDismiss(box.current!)} />
            </>
          )}
          {task && isPull(i.source) && (
            <Act icon={RotateCw} tone="sage" name="Review again" onClick={onStart} />
          )}
        </span>
      </div>
      {m && reply !== null && (
        <form
          className="gate-reply indent"
          onSubmit={async (e) => {
            e.preventDefault();
            setBusy(true);
            if (await tota.attempt(() => api.slackReply(m.channelId, m.thread, reply), `Replied in ${placeOf(m)}`)) setReply(null);
            setBusy(false);
          }}
        >
          <input className="field" autoFocus placeholder={m.thread ? `Reply in thread in ${placeOf(m)}` : `Reply to ${m.user}`} value={reply} onChange={(e) => setReply(e.target.value)} />
          <button className="btn primary" disabled={busy || !reply.trim()}>
            <Send size={13} />
            Send
          </button>
        </form>
      )}
    </div>
  );
}
