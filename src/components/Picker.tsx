import React, { useEffect, useRef, useState } from 'react';
import { Check, ChevronDown } from 'lucide-react';

export interface Option<T extends string> {
  value: T;
  label: string;
  icon?: React.ReactNode;
  note?: string;
}

/** A small button that opens a list of choices, above it unless `below` is set. */
export default function Picker<T extends string>({
  label,
  value,
  options,
  onChange,
  disabled,
  below,
  empty,
  className = '',
}: {
  label: string;
  value: T;
  options: Option<T>[];
  onChange: (v: T) => void;
  disabled?: boolean;
  below?: boolean;
  /** Shown on the button while nothing is chosen. */
  empty?: Omit<Option<T>, 'value'>;
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const now = options.find((o) => o.value === value) ?? empty;

  useEffect(() => {
    if (!open) return;
    (list.current?.querySelector<HTMLElement>('[aria-checked="true"]') ?? (list.current?.firstElementChild as HTMLElement))?.focus();
    const away = (e: MouseEvent) => !wrap.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener('mousedown', away);
    return () => window.removeEventListener('mousedown', away);
  }, [open]);

  const close = () => {
    setOpen(false);
    button.current?.focus();
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    if (!open) {
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
      e.preventDefault();
      setOpen(true);
      return;
    }
    const items = [...(list.current?.children ?? [])] as HTMLElement[];
    const at = items.indexOf(document.activeElement as HTMLElement);
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: items.length - 1 }[e.key];
    if (to !== undefined) items[(to + items.length) % items.length].focus();
    else if (e.key === 'Escape') close();
    else if (e.key === 'Tab') setOpen(false);
    if (to !== undefined || e.key === 'Escape') {
      // Keeps Escape from also closing the dialog around it.
      e.preventDefault();
      e.stopPropagation();
    }
  };

  return (
    <div className={`picker ${className}`} ref={wrap} onKeyDown={onKeyDown}>
      <button ref={button} className="picker-button" aria-label={`${label}: ${now?.label ?? ''}`} aria-haspopup="menu" aria-expanded={open} disabled={disabled} onClick={() => setOpen(!open)}>
        {now?.icon}
        <span className="shelf-text">{now?.label}</span>
        <ChevronDown size={12} className="picker-arrow" />
      </button>
      {open && (
        <div className={`picker-list ${below ? 'below' : ''}`} role="menu" aria-label={label} ref={list}>
          {options.map((o) => (
            <button
              key={o.value}
              role="menuitemradio"
              aria-checked={o.value === value}
              className={o.value}
              onMouseMove={(e) => e.currentTarget.focus()}
              onClick={() => {
                close();
                if (o.value !== value) onChange(o.value);
              }}
            >
              <span className="picker-icon">{o.icon}</span>
              <span className="picker-text">
                <span>{o.label}</span>
                {o.note && <small>{o.note}</small>}
              </span>
              <Check size={14} className="picker-check" />
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
