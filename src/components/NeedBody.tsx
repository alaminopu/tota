import React from 'react';
import { ChevronRight, FileDiff, ListTree, SearchCheck } from 'lucide-react';
import type { Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { readyProposals } from '../lib/desk';
import GateCard from './GateCard';
import ProposalCard from './ProposalCard';
import { ReportSummary } from './Report';

/** Whether there is something to answer, send or look at right in the list. */
export const hasMore = (r: Run) => r.gates.length > 0 || readyProposals(r).length > 0 || r.status === 'review';

/** Everything needed to deal with a task without opening it. */
export default function NeedBody({ run: r, tota, onOpen }: { run: Run; tota: Tota; onOpen: (id: string) => void }) {
  const proposals = readyProposals(r);
  return (
    <div className="need-body">
      {r.gates.map((g) => (
        <GateCard key={g.id} run={r} gate={g} tota={tota} />
      ))}
      {proposals.map((p) => (
        <ProposalCard key={`${p.id}:${p.body}`} run={r} proposal={p} tota={tota}>
          {p.kind === 'pr_review' && r.report && <ReportSummary report={r.report} />}
        </ProposalCard>
      ))}
      {r.status === 'review' && r.evidence?.summary && <p className="need-summary">{r.evidence.summary}</p>}
      <button className="btn small need-open" onClick={() => onOpen(r.id)}>
        {r.status === 'review' ? <FileDiff size={13} /> : r.report ? <SearchCheck size={13} /> : <ListTree size={13} />}
        {r.status === 'review' ? 'Review changes' : r.report ? 'Read the whole review' : 'Open task'}
        <ChevronRight size={12} />
      </button>
    </div>
  );
}
