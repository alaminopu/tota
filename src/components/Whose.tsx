import React, { useState } from 'react';
import { User, Users } from 'lucide-react';
import { radio, radioKeys, useMarker } from './ui';

export type Whose = 'all' | 'mine' | 'team';
const KEY = 'tota-whose';
const CHOICES: { id: Whose; name: string; icon?: React.ReactNode }[] = [
  { id: 'all', name: 'All' },
  { id: 'mine', name: 'Mine', icon: <User size={13} /> },
  { id: 'team', name: 'Team', icon: <Users size={13} /> },
];

/** Remembered, because it is a way of working rather than a search. */
export function useWhose(where: string): [Whose, (w: Whose) => void] {
  const [whose, set] = useState(() => {
    const saved = localStorage.getItem(`${KEY}-${where}`);
    return (CHOICES.find((c) => c.id === saved)?.id ?? 'all') as Whose;
  });
  return [
    whose,
    (w) => {
      localStorage.setItem(`${KEY}-${where}`, w);
      set(w);
    },
  ];
}

export function WhosePicker({ label, value, onChange }: { label: string; value: Whose; onChange: (w: Whose) => void }) {
  const marker = useMarker<HTMLDivElement>();
  return (
    <div className="segmented whose" role="radiogroup" aria-label={label} ref={marker} onKeyDown={radioKeys}>
      {CHOICES.map((c) => (
        <button key={c.id} {...radio(value === c.id)} onClick={() => onChange(c.id)}>
          {c.icon}
          {c.name}
        </button>
      ))}
    </div>
  );
}
