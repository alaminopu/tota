import React, { useState } from 'react';
import { CheckCircle2, ChevronRight, CircleAlert, CircleDot, FileCode2, Info, MessageSquareText, TriangleAlert, Wrench } from 'lucide-react';
import type { Finding, Report } from '../lib/types';
import { plural } from '../lib/format';
import { Md, Reveal } from './ui';

const VERDICTS = {
  approve: { text: 'Looks good', tone: 'sage', icon: CheckCircle2 },
  comment: { text: 'Worth a look', tone: 'amber', icon: MessageSquareText },
  changes: { text: 'Needs changes', tone: 'coral', icon: CircleAlert },
};
const SEVERITY = {
  critical: { name: 'Critical', tone: 'coral', icon: CircleAlert },
  warning: { name: 'Warning', tone: 'amber', icon: TriangleAlert },
  nit: { name: 'Small', tone: '', icon: Info },
};
const ORDER = ['critical', 'warning', 'nit'] as const;
const sorted = (list: Finding[]) => [...list].sort((a, b) => ORDER.indexOf(a.severity) - ORDER.indexOf(b.severity));
const place = (f: Finding) => (f.file ? `${f.file}${f.line ? `:${f.line}` : ''}` : '');

function Verdict({ report }: { report: Report }) {
  const v = VERDICTS[report.verdict] ?? VERDICTS.comment;
  const n = (s: Finding['severity']) => report.findings.filter((f) => f.severity === s).length;
  const counts = ORDER.filter(n).map((s) => `${n(s)} ${SEVERITY[s].name.toLowerCase()}`).join(', ');
  return (
    <div className="verdict">
      <span className={`tag ${v.tone}`}>
        <v.icon size={13} />
        <span>{v.text}</span>
      </span>
      <span className="dim">{counts || 'Nothing found'}</span>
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

export default function ReportView({ report }: { report: Report }) {
  const findings = sorted(report.findings);
  return (
    <div className="report">
      <div className="report-top">
        <Verdict report={report} />
        <Md text={report.summary} />
      </div>
      {findings.length > 0 && (
        <section>
          <h2>{plural(findings.length, 'finding')}</h2>
          <div className="panel">
            {findings.map((f, i) => (
              <FindingRow key={i} f={f} open={f.severity === 'critical' || i === 0} />
            ))}
          </div>
        </section>
      )}
      {report.walkthrough.length > 0 && (
        <section>
          <h2>What this change does</h2>
          <ol className="walk">
            {report.walkthrough.map((s, i) => (
              <li key={i}>
                <h3>{s.title}</h3>
                <Md text={s.text} />
                {s.files.length > 0 && (
                  <div className="walk-files">
                    {s.files.map((f) => (
                      <span key={f} className="mono" title={f}>
                        <FileCode2 size={11} />
                        {f}
                      </span>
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

function FindingRow({ f, open: first }: { f: Finding; open: boolean }) {
  const [open, setOpen] = useState(first);
  const s = SEVERITY[f.severity] ?? { name: 'Note', tone: '', icon: CircleDot };
  return (
    <div className="finding">
      <button className="finding-head" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className={`finding-icon ${s.tone}`} title={s.name}>
          <s.icon size={14} />
        </span>
        <span className="finding-text">
          <span className="setting-title">{f.title}</span>
          <span className="mono dim">{place(f)}</span>
        </span>
        <ChevronRight size={14} className={`chev ${open ? 'open' : ''}`} />
      </button>
      <Reveal open={open}>
        <div className="finding-body">
          <Md text={f.detail} />
          {f.fix && (
            <div className="finding-fix">
              <Wrench size={13} />
              <Md text={f.fix} />
            </div>
          )}
        </div>
      </Reveal>
    </div>
  );
}
