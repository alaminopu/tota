import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export interface HarnessStatus {
  name: string;
  available: boolean;
  binaryPath?: string;
  version?: string;
  cwd: string;
}

export interface HarnessEvent {
  runId: string;
  type: 'started' | 'text_delta' | 'tool_start' | 'tool_end' | 'turn_end' | 'status' | 'error' | 'stopped';
  text?: string;
  toolName?: string;
  timestamp: number;
}

export interface StartRunRequest {
  runId: string;
  prompt: string;
  cwd: string;
  mode: 'code' | 'review' | 'ask';
  provider?: string;
  model?: string;
  thinkingLevel?: string;
}

export interface PiModelInfo {
  provider: string;
  model: string;
  context: string;
  thinking: boolean;
}

export interface PiConfig {
  binaryPath?: string;
  version?: string;
  defaultProvider: string;
  defaultModel: string;
  defaultThinkingLevel: string;
  configuredProviders: string[];
  models: PiModelInfo[];
  settingsPath: string;
  authPath: string;
}

export interface PiTestResult {
  ok: boolean;
  message: string;
}

export interface GitFileChange {
  status: string;
  path: string;
}

export interface PullRequestItem {
  number: number;
  title: string;
  state: string;
  headRefName: string;
  url: string;
  author: string;
}

export interface WorkspaceSnapshot {
  path: string;
  name: string;
  isGit: boolean;
  branch?: string;
  remoteUrl?: string;
  headSha?: string;
  changes: GitFileChange[];
  diff: string;
  ghAvailable: boolean;
  openPrs: PullRequestItem[];
  agentsMd: string;
}

export interface MemoryRule {
  id: string;
  rule: string;
  scope: string;
  createdAt: number;
}

export interface RoutineItem {
  id: string;
  title: string;
  triggerSource: string;
  instruction: string;
  enabled: boolean;
  shadowMode: boolean;
}

export interface PersistedMessage {
  id: string;
  role: 'me' | 'tota' | 'tool' | 'error';
  text: string;
  meta?: string;
  toolName?: string;
}

export interface PersistedRun {
  id: string;
  title: string;
  mode: 'code' | 'review' | 'ask';
  workspace: string;
  status: 'running' | 'done' | 'stopped' | 'error';
  createdAt: number;
  shaAtRun?: string;
  messages: PersistedMessage[];
}

export interface TotaState {
  activeWorkspace: string;
  recentWorkspaces: VecString;
  memory: MemoryRule[];
  routines: RoutineItem[];
  runs: PersistedRun[];
  backlotUrl: string;
  backlotToken: string;
  integrationMode: 'backlot' | 'live';
  slackWebhook: string;
  slackChannels: string;
  linearApiKey: string;
  linearTeam: string;
  githubBaseBranch: string;
  githubDraftDefault: boolean;
  dailyCapUsd: number;
  maxStepsPerRun: number;
  planGateSensitive: boolean;
}
type VecString = string[];

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export async function getHarnessStatus(): Promise<HarnessStatus> {
  if (!isTauriRuntime()) {
    return { name: 'pi', available: false, cwd: '.' };
  }
  return invoke<HarnessStatus>('harness_status');
}

export async function loadAppState(): Promise<TotaState> {
  if (!isTauriRuntime()) {
    return {
      activeWorkspace: '.',
      recentWorkspaces: ['.'],
      memory: [],
      routines: [],
      runs: [],
      backlotUrl: 'http://127.0.0.1:8000',
      backlotToken: 'admin-service-token',
      integrationMode: 'backlot',
      slackWebhook: '',
      slackChannels: '#general, #eng-incidents',
      linearApiKey: '',
      linearTeam: '',
      githubBaseBranch: 'main',
      githubDraftDefault: true,
      dailyCapUsd: 25,
      maxStepsPerRun: 15,
      planGateSensitive: true,
    };
  }
  return invoke<TotaState>('load_app_state');
}

export async function getPiConfig(): Promise<PiConfig> {
  if (!isTauriRuntime()) {
    return {
      defaultProvider: '',
      defaultModel: '',
      defaultThinkingLevel: 'medium',
      configuredProviders: [],
      models: [],
      settingsPath: '~/.pi/agent/settings.json',
      authPath: '~/.pi/agent/auth.json',
    };
  }
  return invoke<PiConfig>('get_pi_config');
}

export async function savePiSettings(
  provider: string,
  model: string,
  thinkingLevel: string,
): Promise<void> {
  return invoke('save_pi_settings', { provider, model, thinkingLevel });
}

export async function savePiApiKey(provider: string, apiKey: string): Promise<void> {
  return invoke('save_pi_api_key', { provider, apiKey });
}

export async function testPiConnection(
  cwd: string,
  provider?: string,
  model?: string,
  thinkingLevel?: string,
): Promise<PiTestResult> {
  return invoke<PiTestResult>('test_pi_connection', { cwd, provider, model, thinkingLevel });
}

export async function saveAppState(state: TotaState): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('save_app_state', { state });
}

export async function inspectWorkspace(cwd: string): Promise<WorkspaceSnapshot> {
  if (!isTauriRuntime()) {
    return {
      path: cwd,
      name: cwd,
      isGit: false,
      changes: [],
      diff: '',
      ghAvailable: false,
      openPrs: [],
      agentsMd: '',
    };
  }
  return invoke<WorkspaceSnapshot>('inspect_workspace', { cwd });
}

export async function pickWorkspaceFolder(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke<string | null>('pick_workspace_folder');
}

export async function saveAgentsMd(cwd: string, content: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('save_agents_md', { cwd, content });
}

export async function createGithubPr(
  cwd: string,
  title: string,
  body: string,
  draft: boolean,
): Promise<string> {
  return invoke<string>('create_github_pr', { cwd, title, body, draft });
}

export async function startHarnessRun(req: StartRunRequest): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('start_run', { req });
}

export async function sendHarnessFollowup(runId: string, message: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('send_followup', { runId, message });
}

export async function stopHarnessRun(runId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('stop_run', { runId });
}

export async function stopAllHarnessRuns(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('stop_all_runs');
}

export interface SlackChannel {
  id: string;
  name: string;
}

export interface SlackMessage {
  channelId: string;
  channelName: string;
  ts: string;
  user: string;
  text: string;
}

export interface LinearIssue {
  id: string;
  identifier: string;
  title: string;
  description: string;
  priority: number;
  state: string;
}

export interface BacklotRepo {
  fullName: string;
  description: string;
  htmlUrl: string;
}

export interface BacklotPr {
  repo: string;
  number: number;
  title: string;
  state: string;
  htmlUrl: string;
}

export interface BacklotSnapshot {
  connected: boolean;
  baseUrl: string;
  slackCount: number;
  linearCount: number;
  githubCount: number;
  channels: SlackChannel[];
  messages: SlackMessage[];
  issues: LinearIssue[];
  repos: BacklotRepo[];
  pullRequests: BacklotPr[];
}

export async function fetchBacklotSnapshot(
  baseUrl = 'http://127.0.0.1:8000',
  token = 'admin-service-token',
): Promise<BacklotSnapshot> {
  if (!isTauriRuntime()) {
    return {
      connected: false,
      baseUrl,
      slackCount: 0,
      linearCount: 0,
      githubCount: 0,
      channels: [],
      messages: [],
      issues: [],
      repos: [],
      pullRequests: [],
    };
  }
  return invoke<BacklotSnapshot>('fetch_backlot_snapshot', { baseUrl, token });
}

export async function postBacklotSlack(
  channel: string,
  text: string,
  threadTs?: string,
  baseUrl = 'http://127.0.0.1:8000',
  token = 'admin-service-token',
): Promise<string> {
  return invoke<string>('post_backlot_slack', { baseUrl, token, channel, text, threadTs });
}

export async function createBacklotPr(
  repoFullName: string,
  title: string,
  body: string,
  head = 'tota/fix',
  baseBranch = 'main',
  baseUrl = 'http://127.0.0.1:8000',
  token = 'admin-service-token',
): Promise<BacklotPr> {
  return invoke<BacklotPr>('create_backlot_pr', {
    baseUrl,
    token,
    repoFullName,
    title,
    body,
    head,
    baseBranch,
  });
}

export async function onHarnessEvent(handler: (ev: HarnessEvent) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<HarnessEvent>('tota:harness-event', (event) => handler(event.payload));
}
