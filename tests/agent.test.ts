import { expect, test } from 'bun:test';
import { agentReady } from '../src/lib/agent';
import type { PiConfig } from '../src/lib/types';

test('an agent is ready when the one that is chosen can start', () => {
  const pi = (more: object) => ({ binaryPath: '/bin/pi', outdated: false, configuredProviders: [], claudeCode: { installed: true, signedIn: true, plan: 'max' }, ...more }) as unknown as PiConfig;
  const claude = { agent: 'claude-code' };
  expect(agentReady(pi({}), claude)).toBe(true);
  // Being signed in there does not choose it.
  expect(agentReady(pi({}), { agent: '' })).toBe(false);
  expect(agentReady(pi({ configuredProviders: ['openai'] }), { agent: '' })).toBe(true);
  expect(agentReady(pi({ configuredProviders: ['openai'], claudeCode: { installed: true, signedIn: false, plan: null } }), claude)).toBe(false);
  expect(agentReady(pi({ binaryPath: undefined }), claude)).toBe(false);
  expect(agentReady(null, claude)).toBe(false);
});
