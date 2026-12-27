import React, { useMemo } from 'react';
import { highlight, type Token } from '../lib/highlight';

export const Tokens = ({ line }: { line: Token[] }) => (
  <>{line.map((t, i) => (t.kind ? <span key={i} className={t.kind}>{t.text}</span> : t.text))}</>
);

/** Code in color. Without a known language it is shown as it is. */
export const Code = React.memo(function Code({ text, language }: { text: string; language?: string }) {
  const lines = useMemo(() => highlight(text, language), [text, language]);
  return (
    <>
      {lines.map((l, i) => (
        <React.Fragment key={i}>
          {i > 0 && '\n'}
          <Tokens line={l} />
        </React.Fragment>
      ))}
    </>
  );
});
