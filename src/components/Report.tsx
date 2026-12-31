import React, { useState } from 'react';
import { Bug, CheckCircle2, ChevronRight, CircleAlert, CircleCheck, CircleDot, CircleSlash, ExternalLink, FileCode2, History, Info, MessageSquarePlus, MessageSquareText, Play, Route, Scale, TriangleAlert, Wrench } from 'lucide-react';
import type { Earlier, Finding, Point, Report } from '../lib/types';
import { plural } from '../lib/format';
import { hostOf } from '../lib/pr';
import { Bit, Bits, Head, type Tone } from './marks';
import { Md, openLink, Reveal } from './ui';

const VERDICTS = {
  approve: { text: 'Looks good', tone: 'sage', icon: CheckCircle2 },
  comment: { text: 'Worth a look', tone: 'amber', icon: MessageSquareText },
  changes: { text: 'Needs changes', tone: 'coral', icon: CircleAlert },
};
const SEVERITY = {
  critical: { name: 'Critical', tone: 'coral' as Tone, icon: CircleAlert },
  warning: { name: 'Warning', tone: 'amber' as Tone, icon: TriangleAlert },
  nit: { name: 'Small', tone: '' as Tone, icon: Info },
};
const ORDER = ['critical', 'warning', 'nit'] as const;
const sorted = (list: Finding[]) => [...list].sort((a, b) => ORDER.indexOf(a.severity) - ORDER.indexOf(b.severity));
/** What became of something from before this review. */
const STATES = {
  open: { name: 'Still open', tone: 'amber' as Tone, icon: CircleDot },
  fixed: { name: 'Fixed', tone: 'sage' as Tone, icon: CircleCheck },
  gone: { name: 'No longer applies', tone: '' as Tone, icon: CircleSlash },
};
const LATER = ['open', 'fixed', 'gone'] as const;
const byState = (list: Earlier[] = []) => [...list].sort((a, b) => LATER.indexOf(a.state) - LATER.indexOf(b.state));
const place = (f: { file: string; line?: number | null }) => (f.file ? `${f.file}${f.line ? `:${f.line}` : ''}` : '');

function Verdict({ report }: { report: Report }) {
  const v = VERDICTS[report.verdict] ?? VERDICTS.comment;
  const n = (s: Finding['severity']) => report.findings.filter((f) => f.severity === s).length;
  const open = byState(report.earlier).filter((e) => e.state === 'open').length;
  return (
    <div className="verdict">
      <span className={`tag ${v.tone}`}>
        <v.icon size={13} />
        <span>{v.text}</span>
      </span>
      <Bits>
        {open > 0 && <Bit icon={History} tone="amber" name={`Still open from before: ${open}`}>{open} still open</Bit>}
        {ORDER.filter(n).map((s) => (
          <Bit key={s} icon={SEVERITY[s].icon} tone={SEVERITY[s].tone} name={SEVERITY[s].name}>{s === 'warning' ? plural(n(s), s) : `${n(s)} ${SEVERITY[s].name.toLowerCase()}`}</Bit>
        ))}
      </Bits>
    </div>
  );
}

/** What there is to settle: what is new, and what is still there from before. */
export const openPoints = (r: Report) => r.findings.length + (r.earlier ?? []).filter((e) => e.state === 'open').length;

/** The gist of a review, for a list. */
export function ReportSummary({ report }: { report: Report }) {
  const open = byState(report.earlier).filter((e) => e.state === 'open');
  const all = [...open.map((e) => ({ ...e, tone: STATES.open.tone, name: STATES.open.name })), ...sorted(report.findings).map((f) => ({ ...f, tone: SEVERITY[f.severity].tone, name: SEVERITY[f.severity].name }))];
  return (
    <div className="report-short">
      <Verdict report={report} />
      <Md text={report.summary} />
      {all.length > 0 && (
        <ul>
          {all.slice(0, 3).map((f, i) => (
            <li key={i}>
              <span className={`dot ${f.tone}`} title={f.name} />
              <span>{f.title}</span>
              <span className="mono dim">{place(f)}</span>
            </li>
          ))}
          {all.length > 3 && <li className="dim">and {all.length - 3} more</li>}
        </ul>
      )}
    </div>
  );
}

/** Opens a file of the change, at a line if there is one. */
export type GoTo = (path: string, line?: number | null) => void;

export default function ReportView({ report, onGo, pictures }: { report: Report; onGo?: GoTo; pictures?: React.ReactNode }) {
  const findings = sorted(report.findings);
  const earlier = byState(report.earlier);
  return (
    <div className="report">
      <div className="report-top">
        <Verdict report={report} />
        <Md text={report.summary} />
      </div>
      {report.missed && <div className="warn report-missed">{report.missed}</div>}
      {earlier.length > 0 && (
        <section>
          <Head icon={History} tone="amber" count={earlier.length}>Earlier findings and comments</Head>
          <div className="panel">
            {earlier.map((e) => (
              <EarlierRow key={e.id} e={e} onGo={onGo} />
            ))}
          </div>
        </section>
      )}
      {findings.length > 0 && (
        <section>
          <Head icon={Bug} tone="coral" count={findings.length}>{earlier.length > 0 ? 'New findings' : 'Findings'}</Head>
          <div className="panel">
            {findings.map((f, i) => (
              <FindingRow key={i} f={f} open={f.severity === 'critical' || i === 0} onGo={onGo} />
            ))}
          </div>
        </section>
      )}
      <Matters report={report} onGo={onGo} />
      {(report.tried || pictures) && (
        <section>
          <Head icon={Play} tone="blue">Trying it out</Head>
          <Md text={report.tried ?? ''} />
          {pictures && <div className="shots">{pictures}</div>}
        </section>
      )}
      {report.walkthrough.length > 0 && (
        <section>
          <Head icon={Route} tone="sage">What this change does</Head>
          <ol className="walk">
            {report.walkthrough.map((s, i) => (
              <li key={i}>
                <h3>{s.title}</h3>
                <Md text={s.text} />
                {s.files.length > 0 && (
                  <div className="walk-files">
                    {s.files.map((f) => (
                      <button key={f} className="mono" title={onGo ? `Show ${f}` : f} disabled={!onGo} onClick={() => onGo?.(f)}>
                        <FileCode2 size={11} />
                        {f}
                      </button>
                    ))}
                  </div>
                )}
              </li>
            ))}
          </ol>
        </section>
      )}
    </div>
  );
}

const MATTERS = [
  { key: 'impact', name: 'Impact', none: 'Nothing changes for users or other code.' },
  { key: 'breaking', name: 'Breaking changes', none: 'None. Nothing that depends on this should break.' },
  { key: 'gaps', name: 'Gaps', none: 'Nothing is missing.' },
] as const;

/** What the change means for whoever has to decide. Older reports don't say. */
function Matters({ report, onGo }: { report: Report; onGo?: GoTo }) {
  const told = MATTERS.flatMap((m) => (report[m.key] ? [{ ...m, points: report[m.key] as Point[] }] : []));
  if (told.length === 0) return null;
  return (
    <section>
      <Head icon={Scale} tone="violet">What it means</Head>
      <dl className="panel matters">
        {told.map(({ key, name, none, points }) => (
          <div key={key} className={key === 'breaking' && points.length > 0 ? 'breaks' : ''}>
            <dt>{name}</dt>
            <dd>
              {points.length === 0 && <span className="dim">{none}</span>}
              {points.map((p, i) => (
                <div key={i} className="matter">
                  <Md text={p.text} />
                  <Place f={p} onGo={onGo} />
                </div>
              ))}
            </dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

/** One thing from before. What the review says about it is in view, what was said back then folds out. */
function EarlierRow({ e, onGo }: { e: Earlier; onGo?: GoTo }) {
  const [open, setOpen] = useState(false);
  const s = STATES[e.state] ?? STATES.open;
  const comment = e.kind === 'comment';
  return (
    <div className={`finding earlier ${e.state}`}>
      <div className="finding-head">
        <span className={`finding-icon ${s.tone}`} title={s.name}>
          <s.icon size={14} />
        </span>
        <div className="finding-text">
          <button className="setting-title" aria-expanded={open} onClick={() => setOpen(!open)}>
            {e.title}
          </button>
          <Md text={`**${s.name}.** ${e.proof}`} />
          <span className="earlier-from">
            <span className="dim">{comment ? `Comment by ${e.by || 'someone'}` : `${e.severity ? SEVERITY[e.severity].name : 'Finding'}, from an earlier review`}</span>
            <Place f={e} onGo={onGo} />
          </span>
        </div>
        <ChevronRight size={14} className={`chev ${open ? 'open' : ''}`} />
      </div>
      <Reveal open={open}>
        <div className="finding-body">
          <Detail f={e} />
          {comment && e.url && (
            <button className="link-btn earlier-link" title="Tota never resolves a comment" onClick={() => openLink(e.url)}>
              <ExternalLink size={13} />
              {e.state === 'open' ? 'Open' : 'Resolve it'} on {hostOf(e.url)}
            </button>
          )}
        </div>
      </Reveal>
    </div>
  );
}

const Place = ({ f, onGo }: { f: { file: string; line?: number | null }; onGo?: GoTo }) =>
  !f.file ? null : onGo ? (
    <button className="mono place" title="Show it in the code" onClick={() => onGo(f.file, f.line)}>
      {place(f)}
    </button>
  ) : (
    <span className="mono dim">{place(f)}</span>
  );

function Detail({ f }: { f: Pick<Finding, 'detail' | 'fix'> }) {
  return (
    <>
      <Md text={f.detail} />
      {f.fix && (
        <div className="finding-fix">
          <Wrench size={13} />
          <Md text={f.fix} />
        </div>
      )}
    </>
  );
}

const Badge = ({ f }: { f: Finding }) => {
  const s = SEVERITY[f.severity] ?? { name: 'Note', tone: '', icon: CircleDot };
  return (
    <span className={`finding-icon ${s.tone}`} title={s.name}>
      <s.icon size={14} />
    </span>
  );
};

function FindingRow({ f, open: first, onGo }: { f: Finding; open: boolean; onGo?: GoTo }) {
  const [open, setOpen] = useState(first);
  return (
    <div className="finding">
      <div className="finding-head">
        <Badge f={f} />
        <span className="finding-text">
          <button className="setting-title" aria-expanded={open} onClick={() => setOpen(!open)}>
            {f.title}
          </button>
          <Place f={f} onGo={onGo} />
        </span>
        <ChevronRight size={14} className={`chev ${open ? 'open' : ''}`} />
      </div>
      <Reveal open={open}>
        <div className="finding-body">
          <Detail f={f} />
        </div>
      </Reveal>
    </div>
  );
}

/** A finding next to the code it is about. */
export function FindingNote({ f, onGo, onUse }: { f: Finding; onGo?: GoTo; onUse?: () => void }) {
  return (
    <div className={`note-card ${SEVERITY[f.severity]?.tone ?? ''}`}>
      <Badge f={f} />
      <div className="note-text">
        <span className="setting-title">{f.title}</span>
        {onGo && <Place f={f} onGo={onGo} />}
        <Detail f={f} />
        {onUse && (
          <div className="note-foot">
            <button className="link-btn" title="Start a comment on this line with these words" onClick={onUse}>
              <MessageSquarePlus size={13} />
              Use as my comment
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

/** Earlier findings that are still there, to show next to the code like the new ones. Comments are on the pull request itself. */
export const stillThere = (report: Report): Finding[] =>
  byState(report.earlier)
    .filter((e) => e.kind === 'finding' && e.state === 'open')
    .map((e) => ({ severity: e.severity || 'warning', title: e.title, file: e.file, line: e.line, detail: `**Still open.** ${e.proof}\n\n${e.detail}`, fix: e.fix }));

/** A finding in the words of a comment. */
export const asComment = (f: Finding) => [`**${f.title}**`, f.detail, f.fix && `**Fix:** ${f.fix}`].filter(Boolean).join('\n\n');
