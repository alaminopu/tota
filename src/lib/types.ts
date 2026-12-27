export type Mode = 'code' | 'review' | 'ask';
/** What a task may do: only look, edit after you approve a plan, edit right away, or do everything up to the pull request. */
export type Access = 'read' | 'plan' | 'edit' | 'auto';
export type Status = 'queued' | 'running' | 'waiting' | 'review' | 'done' | 'stopped' | 'error';

export interface Message {
  id: string;
  role: 'user' | 'assistant' | 'tool' | 'error' | 'info';
  text: string;
  at: number;
  tool?: string;
  output?: string;
  ok?: boolean;
}

export interface Source {
  kind: 'linear' | 'slack' | 'github';
  id: string;
  label: string;
  url?: string;
  channel?: string;
  ts?: string;
}

export interface Gate {
  id: string;
  kind: string;
  payload: Record<string, any>;
}

export interface PullRequest {
  url: string;
  number: number;
  state: string;
  isDraft: boolean;
  checks: 'pass' | 'fail' | 'pending' | 'none';
  review: string;
}

export interface Evidence {
  summary?: string;
  verification?: string;
  assumptions?: string[];
  untested?: string[];
  prTitle?: string;
}

export interface Run {
  id: string;
  title: string;
  mode: Mode;
  /** Unset on tasks from older versions. */
  allowEdits?: boolean | null;
  autopilot?: boolean;
  /** Attempts to fix failing checks since your last message. */
  autoRounds?: number;
  workspace: string;
  status: Status;
  createdAt: number;
  updatedAt: number;
  baseSha?: string;
  headSha?: string;
  baseBranch?: string;
  branch?: string;
  worktree?: string;
  sessionFile?: string;
  model?: string;
  untrusted: boolean;
  routineId?: string;
  source?: Source;
  evidence?: Evidence;
  pr?: PullRequest;
  settledTree?: string;
  appliedTree?: string;
  outcome?: 'applied' | 'discarded' | 'pr';
  /** The user has seen that this task failed. */
  seen?: boolean;
  costUsd: number;
  steps: number;
  filesChanged: number;
  additions: number;
  deletions: number;
  gates: Gate[];
  messages: Message[];
}

export interface FileChange {
  path: string;
  status: string;
  additions: number;
  deletions: number;
}

export interface Changes {
  tree: string;
  files: FileChange[];
  diff: string;
  warnings: string[];
}

export interface Workspace {
  path: string;
  name: string;
  exists: boolean;
  isGit: boolean;
  hasCommits: boolean;
  branch?: string;
  remoteUrl?: string;
  headSha?: string;
  changedFiles: number;
  agentsMd: string;
}

export interface Config {
  version: number;
  activeWorkspace: string;
  recentWorkspaces: string[];
  workspaces: Record<string, { setupCommand: string; autoMerge?: boolean }>;
  memory: { id: string; rule: string; workspace: string; createdAt: number }[];
  slackChannels: string;
  linearTeam: string;
  githubDraftDefault: boolean;
  dailyCapUsd: number;
  maxStepsPerRun: number;
  maxConcurrent: number;
  maxRoutineRunsPerDay: number;
  planGateSensitive: boolean;
  sensitivePaths: string[];
  sandbox: boolean;
  notifications: boolean;
  /** Inbox items the user put away, and when. Newer activity brings them back. */
  inboxDismissed: Record<string, number>;
}

export interface Trigger {
  kind: 'slack' | 'linear' | 'github' | 'schedule';
  channel: string;
  keyword: string;
  label: string;
  everyMinutes: number;
  dailyAt: string;
}

export interface Routine {
  id: string;
  title: string;
  enabled: boolean;
  workspace: string;
  trigger: Trigger;
  instruction: string;
  mode: Mode;
  autopilot?: boolean;
  createdAt: number;
  lastFiredAt?: number | null;
  lastCheckedAt?: number | null;
  lastError?: string | null;
}

export interface Feed<T> {
  configured: boolean;
  account: string;
  error?: string | null;
  items: T[];
}

export interface SlackMessage {
  channelId: string;
  channel: string;
  ts: string;
  user: string;
  text: string;
  isBot: boolean;
}

export interface Issue {
  id: string;
  identifier: string;
  title: string;
  description: string;
  url: string;
  priority: number;
  state: string;
  labels: string[];
  assignee: string;
  updatedAt: string;
}

export interface Pr {
  number: number;
  title: string;
  branch: string;
  url: string;
  author: string;
  isDraft: boolean;
  checks: PullRequest['checks'];
  updatedAt: string;
}

export interface Inbox {
  slack: Feed<SlackMessage>;
  linear: Feed<Issue>;
  github: Feed<Pr>;
}

export interface PiConfig {
  binaryPath?: string;
  version?: string;
  defaultProvider: string;
  defaultModel: string;
  defaultThinkingLevel: string;
  configuredProviders: string[];
  models: { provider: string; model: string; context: string; thinking: boolean }[];
  /** pi's suggested model for each provider that is ready. */
  recommended: Record<string, string>;
  kinds: Record<string, 'api_key' | 'oauth'>;
  outdated: boolean;
}

export interface Integration {
  id: string;
  name: string;
  preset: string;
  url: string;
  command: string;
  enabled: boolean;
  status: 'off' | 'connecting' | 'connected' | 'signin' | 'error';
  error?: string | null;
  tools: { name: string; description: string; readOnly: boolean }[];
  hasToken: boolean;
  envNames: string[];
}

export interface Boot {
  config: Config;
  routines: Routine[];
  runs: Run[];
  paused: boolean;
  spentToday: number;
  secrets: { slack: boolean; linear: boolean };
  platform: string;
  home: string;
}

export interface Activity {
  spend: Record<string, number>;
  audit: { at: number; action: string; detail: string; runId?: string }[];
  spentToday: number;
}

export interface StartRequest {
  prompt: string;
  title?: string;
  mode: Mode;
  workspace: string;
  planFirst?: boolean;
  /** Whether it may change files, in its own copy. Unset: only Code tasks may. */
  canEdit?: boolean;
  /** Work without approvals, then open and look after the pull request. */
  autopilot?: boolean;
  includeUncommitted?: boolean;
  source?: Source;
}
