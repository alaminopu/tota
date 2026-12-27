import type { Config, PiConfig } from './types';

export const CLAUDE_CODE = 'claude-code';
/** The names Claude Code knows its models by. Each stands for the newest of its kind. */
export const CLAUDE_MODELS = ['fable', 'opus', 'sonnet', 'haiku'];
export const modelName = (m: string) => (CLAUDE_MODELS.includes(m) ? m[0].toUpperCase() + m.slice(1) : m);

export const usesClaudeCode = (c: Pick<Config, 'agent'>) => c.agent === CLAUDE_CODE;

/** pi brings the tools for both, so it is always needed. */
export const agentReady = (pi: PiConfig | null, c: Pick<Config, 'agent'> | null) =>
  !!pi?.binaryPath && !pi.outdated && !!c && (usesClaudeCode(c) ? pi.claudeCode.signedIn : pi.configuredProviders.length > 0);
