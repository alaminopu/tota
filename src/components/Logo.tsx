import React from 'react';
import { LOGOS } from '../lib/logos';

/** Names that differ from the logo they use. */
const ALIAS: Record<string, string> = {
  'grafana-cloud': 'grafana', 'openai-codex': 'openai', 'github-copilot': 'githubcopilot', google: 'googlegemini', 'google-ai-ultra': 'googlegemini', anthropic: 'claude',
};
/** For services without a logo here: a steady color for each name. */
const TINTS = ['#2c6bed', '#1f8a63', '#b8621b', '#8a4fd0', '#c23f6b', '#1b7f95'];

/** A service's logo on its brand color. Decorative: the name is always written next to it. */
export default function Logo({ id, name, size = 30 }: { id: string; name: string; size?: number }) {
  const logo = LOGOS[ALIAS[id] ?? id];
  const tint = TINTS[[...name].reduce((n, c) => n + c.charCodeAt(0), 0) % TINTS.length];
  return (
    <span className="logo" aria-hidden style={{ width: size, height: size, borderRadius: size * 0.27, background: logo?.color ?? tint }}>
      {logo ? (
        <svg viewBox="0 0 24 24" width={size * 0.56} height={size * 0.56} fill="currentColor">
          <path d={logo.path} />
        </svg>
      ) : (
        <span style={{ fontSize: size * 0.45 }}>{name[0]?.toUpperCase()}</span>
      )}
    </span>
  );
}
