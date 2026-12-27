import React, { useState } from 'react';
import { Bug, CheckCircle2, ChevronRight, CircleAlert, CircleDot, FileCode2, Info, MessageSquarePlus, MessageSquareText, Play, Route, TriangleAlert, Wrench } from 'lucide-react';
import type { Finding, Report } from '../lib/types';
import { Bit, Bits, Head, type Tone } from './marks';
import { Md, Reveal } from './ui';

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
const place = (f: Finding) => (f.file ? `${f.file}${f.line ? `:${f.line}` : ''}` : '');

function Verdict({ report }: { report: Report }) {
  const v = VERDICTS[report.verdict] ?? VERDICTS.comment;
  const n = (s: Finding['severity']) => report.findings.filter((f) => f.severity === s).length;
  return (
    <div className="verdict">
      <span className={`tag ${v.tone}`}>
        <v.icon size={13} />
        <span>{v.text}</span>
      </span>
      <Bits>
        {ORDER.filter(n).map((s) => (
          <Bit key={s} icon={SEVERITY[s].icon} tone={SEVERITY[s].tone} name={`${SEVERITY[s].name}: ${n(s)}`}>{n(s)}</Bit>
        ))}
      </Bits>
    </div>
  );
}

/** The gist of a review, for a list. */
export function ReportSummary({ report }: { report: Report }) {
  const all = sorted(report.findings);
  return (
    <div className="report-short">
      <Verdict report={report} />
      <Md text={report.summary} />
      {all.length > 0 && (
        <ul>
          {all.slice(0, 3).map((f, i) => (
            <li key={i}>
              <span className={`dot ${SEVERITY[f.severity].tone}`} title={SEVERITY[f.severity].name} />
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
  return (
    <div className="report">
      <div className="report-top">
        <Verdict report={report} />
        <Md text={report.summary} />
      </div>
      {findings.length > 0 && (
        <section>
          <Head icon={Bug} tone="coral" count={findings.length}>Findings</Head>
          <div className="panel">
            {findings.map((f, i) => (
              <FindingRow key={i} f={f} open={f.severity === 'critical' || i === 0} onGo={onGo} />
            ))}
          </div>
        </section>
      )}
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

const Place = ({ f, onGo }: { f: Finding; onGo?: GoTo }) =>
  !f.file ? null : onGo ? (
    <button className="mono place" title="Show it in the code" onClick={() => onGo(f.file, f.line)}>
      {place(f)}
    </button>
  ) : (
    <span className="mono dim">{place(f)}</span>
  );

function Detail({ f }: { f: Finding }) {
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

/** A finding in the words of a comment. */
export const asComment = (f: Finding) => [`**${f.title}**`, f.detail, f.fix && `**Fix:** ${f.fix}`].filter(Boolean).join('\n\n');
