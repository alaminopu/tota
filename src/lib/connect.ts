import type { Boot, Inbox, Integration, Shared, Trigger, Workflow } from './types';

export type Service = keyof Inbox;
export const SERVICE_NAMES: Record<Service, string> = { slack: 'Slack', linear: 'Linear', jira: 'Jira', github: 'GitHub', gitlab: 'GitLab', sentry: 'Sentry' };

/**
 * How a service is connected. `tools` means only its tools work for tasks: they can look things up there,
 * but Today, the inbox and routines need a connection of their own.
 */
export type Link = 'on' | 'tools' | 'off' | 'checking';
export type Known = { secrets: Boot['secrets']; inbox: Inbox | null; integrations: Integration[]; config?: { slackChannels?: string; desk?: { slackUser?: string }; workflows?: Workflow[] } | null; shared?: Record<string, Shared> };

/** Which of the services in the catalog gives tasks the same service's tools. */
const TOOLS: Record<Service, string | null> = { slack: 'slack', linear: 'linear', jira: 'atlassian', github: 'github', gitlab: null, sentry: 'sentry' };
export const serviceOf = (preset: string) => (Object.keys(TOOLS) as Service[]).find((s) => TOOLS[s] === preset);

/**
 * The only place that decides this, so that no two screens can disagree. A saved token counts at once. The inbox is
 * fetched, so it can be behind, and only GitHub, which has no token here, has to wait for it.
 */
export function linkOf(service: Service, { secrets, inbox, integrations }: Known): Link {
  if (service === 'github' ? inbox?.github.configured : secrets[service]) return 'on';
  if (service === 'github' && !inbox) return 'checking';
  return integrations.some((i) => i.enabled && i.status === 'connected' && i.preset === TOOLS[service]) ? 'tools' : 'off';
}

/** What a routine still needs before it can start, if anything. */
export function needs({ kind, messages }: Pick<Trigger, 'kind' | 'messages'>, known: Known): { service: Service; text: string; action: string } | null {
  if (kind === 'schedule') return null;
  const link = linkOf(kind, known);
  if (link === 'on' && kind === 'slack' && messages) {
    if (messages === 'direct' && known.secrets.slackAs !== 'user') return { service: kind, text: 'Direct messages need your own Slack token, not a bot’s.', action: 'Change token' };
    if (!known.config?.desk?.slackUser) return { service: kind, text: 'Tota doesn’t know which person in Slack you are yet.', action: 'Choose' };
  }
  // A project on GitLab starts them just as well.
  if (link === 'on' || link === 'checking' || (kind === 'github' && linkOf('gitlab', known) === 'on')) return null;
  const name = kind === 'github' ? 'GitHub or GitLab' : SERVICE_NAMES[kind];
  if (link === 'tools') return { service: kind, text: toolsOnly(kind), action: kind === 'github' ? 'Sign in' : 'Add token' };
  return { service: kind, text: `${name} isn’t connected yet, so this won’t start.`, action: 'Connect' };
}

export const toolsOnly = (service: Service) =>
  `${SERVICE_NAMES[service]}’s tools are connected, so tasks can use them. Today, the inbox and routines need ${service === 'github' ? 'GitHub’s own sign-in' : `a ${SERVICE_NAMES[service]} token`} as well.`;

/** Lets only the answer to the newest question through. An older one can arrive last, and be out of date. */
export function newest() {
  let asked = 0;
  return () => {
    const mine = ++asked;
    return () => mine === asked;
  };
}
