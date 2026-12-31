export type Mode = 'code' | 'review' | 'ask';
/** What a task is to the user. Research is a question underneath. */
export type Kind = Mode | 'research';
/** What a task may do: only look, edit after you approve a plan, edit right away, also run its commands without asking, or do everything up to the pull request. */
export type Access = 'read' | 'plan' | 'edit' | 'free' | 'auto';
export type Status = 'queued' | 'running' | 'waiting' | 'review' | 'done' | 'stopped' | 'error';

export interface Message {
  /** A step of the workflow that began or ended here. */
  step?: FlowStep;
  /** From the agent that checks the change, not the one that made it. */
  reviewer?: boolean;
  id: string;
  role: 'user' | 'assistant' | 'tool' | 'error' | 'info' | 'change';
  text: string;
  /** Names of the pictures you sent along. */
  pictures?: string[];
  at: number;
  /** The thread it came from, when you did not write it. */
  from?: { id: string; title: string; workspace: string };
  tool?: string;
  output?: string;
  ok?: boolean;
  change?: Change;
}

/** Something the agent changed about Tota itself, or would like to. */
export interface Change {
  area: 'settings' | 'routine' | 'rule' | 'project' | 'task' | 'connection';
  /** Empty for settings. */
  op: '' | 'add' | 'edit' | 'remove' | 'set_up' | 'order' | 'start_now' | 'unqueue' | 'stop' | 'try_again' | 'archive' | 'bring_back' | 'delete';
  title: string;
  /** `at` is the project, when it is only for that. */
  rows: { at: string; name: string; from: string; to: string }[];
  text: string;
  /** The rule before. */
  was: string;
  undone?: boolean;
  /** It can't be taken back. */
  fixed?: boolean;
}

export interface Source {
  kind: 'linear' | 'jira' | 'sentry' | 'slack' | 'github' | 'gitlab';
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
  /** It can't be merged, because `base` changed the same lines. */
  conflicts?: boolean;
  base?: string;
}

export interface Evidence {
  summary?: string;
  verification?: string;
  assumptions?: string[];
  untested?: string[];
  prTitle?: string;
  /** Ids of other Sentry errors this change fixes. */
  alsoFixes?: string[];
}

/** Something ready to leave Tota. Only you, or a setting you chose, sends it. */
export interface Proposal {
  id: string;
  kind: 'slack_reply' | 'linear_issue' | 'linear_comment' | 'jira_issue' | 'jira_comment' | 'github_issue' | 'gitlab_issue' | 'sentry_comment' | 'pr_review';
  /** Where it goes: `#eng`, `ENG-103`, `PR #12`, `MR !12`. */
  target: string;
  title: string;
  body: string;
  state: 'ready' | 'sent' | 'dismissed';
  url: string;
  error?: string | null;
}

export interface Finding {
  severity: 'critical' | 'warning' | 'nit';
  title: string;
  file: string;
  line?: number | null;
  detail: string;
  fix: string;
}

/** Something short about the change, with its place in the code if there is one. */
export interface Point {
  text: string;
  file: string;
  line?: number | null;
}

/** A finding or review comment from before this review, and what became of it. */
export interface Earlier extends Omit<Finding, 'severity'> {
  id: string;
  kind: 'finding' | 'comment';
  /** Empty on a comment that did not come from a finding. */
  severity: Finding['severity'] | '';
  /** Who wrote the comment, and where it is. */
  by: string;
  url: string;
  state: 'open' | 'fixed' | 'gone';
  proof: string;
}

export interface Report {
  verdict: 'approve' | 'comment' | 'changes';
  summary: string;
  walkthrough: { title: string; text: string; files: string[] }[];
  findings: Finding[];
  /** What was run to try the change, and what came of it. */
  tried?: string;
  /** What changes, what could break and what is missing. Empty: nothing does. Unset on older reports. */
  impact?: Point[] | null;
  breaking?: Point[] | null;
  gaps?: Point[] | null;
  /** The open ones first. */
  earlier?: Earlier[];
  /** What the review could not go through. */
  missed?: string;
}

/** How far Tota goes by itself: not at all, get it ready for you, or finish it. */
export type Level = 'off' | 'prepare' | 'do';

export interface DeskConfig {
  /** You have looked at these settings and turned them on. */
  on: boolean;
  reviews: Level;
  issues: Level;
  mentions: Level;
  /** List direct messages too, and replies in threads you wrote in. Unset: yes. */
  slackDirect?: boolean;
  slackThreads?: boolean;
  ownPrs: Level;
  errors: Level;
  perDay: number;
  /** Which project a Linear team (`ENG`), a Jira project (`jira:ENG`), a Sentry project (`sentry:shop`) or `slack` belongs to. */
  projects: Record<string, string>;
  /** Your instructions for each kind of work. */
  notes?: Partial<Record<keyof WorkLevels, string>>;
  /** The workflow of the tasks for issues and errors. Unset: the project's, and Bug fix. */
  workflows?: { issues?: string; errors?: string };
  slackUser: string;
}

export interface DeskItem {
  key: string;
  /** 'open' is any other pull request. */
  kind: 'review' | 'pr' | 'issue' | 'error' | 'mention' | 'message' | 'open';
  title: string;
  detail: string;
  who: string;
  url: string;
  source: Source;
  workspace: string;
  at: number;
  checks: 'pass' | 'fail' | 'pending' | 'none' | '';
  review: string;
  isDraft: boolean;
  /** Your own pull requests: review comments waiting for an answer. */
  comments?: number;
  priority: number;
  state: string;
  additions: number;
  deletions: number;
  runId?: string | null;
  /** Why nothing was started by itself. */
  held?: string | null;
  dismissed: boolean;
  /** Pull requests: the author is in one of your teams. */
  team: boolean;
  /** Reviews: asked of one of your teams, not of you by name. */
  viaTeam?: boolean;
}

/** One thing of the plan, as it was when it was made. */
export interface PlanStep {
  /** A desk item's key, or a task's id. */
  key: string;
  kind: DeskItem['kind'] | 'task';
  title: string;
  why: string;
  url: string;
  workspace: string;
  source?: Source | null;
}

/** A decision, or something you still have to get back to, that an agent kept from your last days. */
export interface Note {
  id: string;
  kind: 'decision' | 'follow_up';
  text: string;
  who: string;
  /** Where it came from: a task by its id, or a desk item by its key. */
  from: Omit<PlanStep, 'why'>;
  /** The local date it is from. */
  day: string;
  at: number;
  /** When you ticked it off. */
  doneAt?: number | null;
}

/** The last day you worked, in short. */
export interface Brief {
  /** Local date. Empty if there is none. */
  day: string;
  recap: string;
  facts: { finished: number; failed: number; opened: number; merged: number; sent: number };
  decisions: Note[];
  followUps: Note[];
}

export interface Desk {
  checkedAt: number;
  items: DeskItem[];
  errors: { source: 'github' | 'gitlab' | 'linear' | 'jira' | 'sentry' | 'slack'; message: string }[];
  startedToday: number;
  /** Every other open pull request. */
  open: DeskItem[];
  /** Why nothing can be told to be the team's. */
  teamNote: string;
  /** Today's order, if you asked for one. */
  plan?: { at: number; runId: string; intro: string; steps: PlanStep[] } | null;
  /** Missing when there is nothing to show. */
  brief?: Brief | null;
}

export interface CalEvent {
  id: string;
  title: string;
  start: number;
  end: number;
  allDay: boolean;
  location: string;
  join: string;
}

export interface Day {
  date: string;
  events: CalEvent[];
  calendarError?: string | null;
  runs: Run[];
  moments: { at: number; action: string; detail: string; runId?: string | null }[];
  spentUsd: number;
}

export interface FlowStep {
  /** plan, reproduce, code, test, fix or pr. Anything else is a review. */
  id: string;
  name: string;
  state: 'done' | 'now' | 'todo' | 'failed' | 'skipped';
  note?: string;
}

/** Something that has to be true when the task is done. */
export interface FlowGoal {
  text: string;
  /** Empty until the reviewer looked. */
  met: 'yes' | 'no' | 'unsure' | '';
  proof: string;
}

/** What a task goes through before its pull request. */
export interface Workflow {
  id: string;
  name: string;
  /** bug: it is shown with a failing test before the fix. plan: it starts with a plan. */
  start: 'plan' | 'bug';
  /** For the agent that does the work. */
  notes: string;
  /** Run the project's check. */
  test: boolean;
  /** Each by a fresh agent, one after the other. */
  reviews: FlowReview[];
  /** How often it goes back before you are asked. */
  rounds: number;
}

export interface FlowReview {
  id: string;
  name: string;
  notes: string;
  /** Empty: the task's own. */
  model: string;
}

/** What a project brings in its own file, and the user's word on it. */
export interface Shared {
  /** On the main branch. */
  there: Workflow[];
  /** What tasks use, as it was when the user said yes. */
  agreed: Workflow[];
  /** What they said no to. Null: that it is gone. */
  no: Record<string, Workflow | null>;
  /** Why the file can't be read. */
  wrong: string;
}

export interface Flow {
  kind: 'feature' | 'bug';
  by?: Workflow;
  steps: FlowStep[];
  goals: FlowGoal[];
  round: number;
  /** Why it waits for you. */
  held: string;
  /** The step that found the last problem. */
  failedAt?: string;
}

/** A part of the work that a research ended with. */
export interface Part {
  id: string;
  title: string;
  text: string;
  doneWhen: string[];
  flow: 'feature' | 'bug' | 'quick';
  /** The earlier parts it builds on, by their ids. */
  needs: string[];
  /** The task made from it, which may be deleted by now. */
  run?: string | null;
}

export interface Run {
  /** Ends with a design and parts, and never changes files. */
  research?: boolean;
  parts?: Part[];
  /** The part of its parent's work it does. */
  part?: { id: string; needs: string[] };
  /** The steps it goes through, if it has a workflow. */
  flow?: Flow;
  /** Its place in the project's queue, lowest first, until its turn. */
  line?: number | null;
  /** What the first one in the queue waits for. */
  lineWhy?: string;
  /** When it started from the queue. */
  lineAt?: number | null;
  id: string;
  title: string;
  mode: Mode;
  /** Unset on tasks from older versions. */
  allowEdits?: boolean | null;
  autopilot?: boolean;
  /** It read the user's day, and can hand out work from there. */
  readDay?: boolean;
  /** How much work it handed out from there. */
  dayStarted?: number;
  noAsk?: boolean;
  /** Attempts to fix failing checks since your last message. */
  autoRounds?: number;
  deskKey?: string | null;
  /** The pull request's commit when its review started. */
  reviewedSha?: string | null;
  proposals?: Proposal[];
  report?: Report | null;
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
  /** Autopilot is on, but waits for you. */
  autoHeld?: boolean;
  /** Tota looks after its pull request: failing checks and review comments. */
  care?: boolean;
  /** What Tota's last look at the pull request came to. */
  watch?: { at: number; text: string; trouble: boolean } | null;
  /** The task it was started from. */
  parent?: string | null;
  /** Tasks that wait for its result. */
  reportTo?: string[];
  /** The user has seen that this task failed. */
  seen?: boolean;
  /** Finds out how the project runs, and leaves nothing behind. */
  setsUp?: boolean;
  /** The user put this finished task out of sight. */
  archived?: boolean;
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

/** A pull request as GitHub or GitLab has it. */
export interface PrView {
  url: string;
  number: number;
  title: string;
  body: string;
  author: string;
  state: 'OPEN' | 'MERGED' | 'CLOSED';
  isDraft: boolean;
  base: string;
  branch: string;
  /** The commit the changes belong to. */
  head: string;
  files: FileChange[];
  diff: string;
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

/** What Tota does by itself with each kind of work. */
export type WorkLevels = Pick<DeskConfig, 'reviews' | 'mentions' | 'ownPrs' | 'issues' | 'errors'>;

/** A project's own settings. */
/** How a project runs, as found out by a task or written by you. */
export interface HowTo {
  setup: string;
  check: string;
  run: string;
  url: string;
  notes: string;
  at: number;
  /** The task that found it out. None once you edited it. */
  runId?: string | null;
}

export interface ProjectConfig {
  setupCommand: string;
  autoMerge?: boolean;
  /** Look after the pull requests Tota opens here until they are merged. */
  lookAfter?: boolean;
  /** Unset: as everywhere. */
  levels?: WorkLevels | null;
  /** With its own levels: instructions on top of the general ones. */
  notes?: Partial<Record<keyof WorkLevels, string>>;
  /** The same for the workflows of its issues and errors. */
  workflows?: { issues?: string; errors?: string };
  /** `provider/model`, or empty for the general one. */
  model?: string;
  /** What a new Code task may do. Empty: edit. */
  access?: Access | '';
  /** The workflow of a new Code task. Empty: Feature. `none`: none. */
  workflow?: string;
  /** Reviews of pull requests from this repository run their code. */
  runReviews?: boolean;
  /** It was just added, and waits to be set up. */
  setUpDue?: boolean;
}

export interface Config {
  version: number;
  /** Counts the saves, so an old copy never replaces a newer one. */
  rev?: number;
  /** Empty: not chosen since it is kept here. */
  theme?: '' | 'system' | 'light' | 'dark';
  activeWorkspace: string;
  recentWorkspaces: string[];
  workspaces: Record<string, ProjectConfig>;
  memory: { id: string; rule: string; workspace: string; createdAt: number }[];
  slackChannels: string;
  linearTeam: string;
  jiraProject: string;
  githubDraftDefault: boolean;
  dailyCapUsd: number;
  maxStepsPerRun: number;
  maxConcurrent: number;
  maxRoutineRunsPerDay: number;
  planGateSensitive: boolean;
  sensitivePaths: string[];
  sandbox: boolean;
  notifications: boolean;
  /** Show the icon in the menu bar, and keep working when the window closes. */
  menuBar: boolean;
  /** A shortcut that opens a box for a new task from any app. */
  quickKeys: boolean;
  /** Find out how a project runs as soon as it is added. */
  setUpProjects: boolean;
  /** Plan my day also starts work on what is in the plan. */
  planStarts: boolean;
  /** 'claude-code', or else pi, which has its own settings. */
  agent: string;
  claudeModel: string;
  claudeEffort: string;
  /** The ones you made or changed. */
  workflows?: Workflow[];
  desk: DeskConfig;
  /** Inbox items the user put away, and when. Newer activity brings them back. */
  inboxDismissed: Record<string, number>;
}

export interface Trigger {
  kind: 'slack' | 'linear' | 'jira' | 'sentry' | 'github' | 'schedule';
  /** For Slack: messages that mention you, direct messages to you, or, left out, those in `channel`. */
  messages?: '' | 'mentions' | 'direct';
  channel: string;
  /** For a Slack channel: messages from apps count too. */
  bots?: boolean;
  keyword: string;
  label: string;
  everyMinutes: number;
  dailyAt: string;
  /** For a schedule: 1 for Monday to 7 for Sunday. None is every day. */
  days?: number[];
}

/** One time a routine started a task, or tried to. */
export interface Firing {
  at: number;
  title: string;
  runId?: string | null;
  /** How that task ended, once it is deleted. */
  ended?: Run['status'] | null;
  error?: string | null;
  times: number;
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
  /** For Code: a workflow. Empty: none. */
  workflow?: string;
  /** For Ask: what it picks from the user's day starts without asking. */
  startsWork?: boolean;
  createdAt: number;
  lastFiredAt?: number | null;
  lastCheckedAt?: number | null;
  lastError?: string | null;
  /** Oldest first. */
  history?: Firing[];
}

export interface Feed<T> {
  configured: boolean;
  account: string;
  error?: string | null;
  items: T[];
  teamNote?: string;
  /** What could not be looked at, when the rest could. */
  note?: string;
}

export interface SlackMessage {
  channelId: string;
  channel: string;
  ts: string;
  user: string;
  text: string;
  isBot: boolean;
  /** The newest message, when this is several. */
  latest: string;
  /** Where an answer goes. Empty: into the conversation itself. */
  thread: string;
  why: '' | 'mention' | 'direct' | 'thread';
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
  /** The author is in one of your teams. */
  team: boolean;
}

export interface Inbox {
  slack: Feed<SlackMessage>;
  linear: Feed<Issue>;
  jira: Feed<Issue>;
  github: Feed<Pr>;
  gitlab: Feed<Pr>;
  sentry: Feed<Issue>;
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
  /** The model a task gets that has none of its own, as `provider/model`. */
  usual?: string | null;
  /** Models that can't be shown a picture, as `provider/model`. */
  blind?: string[];
  kinds: Record<string, 'api_key' | 'oauth'>;
  outdated: boolean;
  /** The Claude Code on this computer. `plan` is null when Anthropic bills its use. */
  claudeCode: { installed: boolean; signedIn: boolean; /** It gave no answer. */ unknown?: boolean; plan: string | null };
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
  /** By project folder. */
  howto: Record<string, HowTo>;
  shared: Record<string, Shared>;
  secrets: { slack: boolean; /** `user` with a personal token, `bot` with a bot's. */ slackAs: string; linear: boolean; jira: boolean; gitlab: boolean; gitlabHost: string; sentry: boolean; calendar: boolean };
  platform: string;
  home: string;
}

export interface Activity {
  spend: Record<string, number>;
  audit: { at: number; action: string; detail: string; runId?: string }[];
  spentToday: number;
}

/** A task's terminal. Pieces up to `n` are in `text`. */
export interface TermShown {
  key: number;
  text: string;
  n: number;
  ended: boolean;
  /** In the task's own copy, not the project itself. */
  copy: boolean;
}
export interface TermPiece {
  id: string;
  key: number;
  n: number;
  text: string;
  ended: boolean;
}

export interface StartRequest {
  /** Wait in the project's queue instead of starting right away. */
  queue?: boolean;
  prompt: string;
  /** As data addresses. */
  pictures?: string[];
  title?: string;
  mode: Mode;
  workspace: string;
  planFirst?: boolean;
  /** Whether it may change files, in its own copy. Unset: only Code tasks may. */
  canEdit?: boolean;
  /** Work without approvals, then open and look after the pull request. */
  autopilot?: boolean;
  noAsk?: boolean;
  includeUncommitted?: boolean;
  source?: Source;
  /** The id of the workflow of a Code task, or `usual` for the project's. Unset: none. */
  flow?: string;
  /** For Ask: end with a design and a split into parts. */
  research?: boolean;
  /** Makes it a sub-thread of that task. */
  parent?: string;
}

export interface PrTarget {
  base: string;
  commits: string[];
}
