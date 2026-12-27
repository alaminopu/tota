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
  recentWorkspaces: string[];
  memory: MemoryRule[];
  routines: RoutineItem[];
  runs: PersistedRun[];
  slackWebhook: string;
  linearTeam: string;
  dailyCapUsd: number;
  planGateSensitive: boolean;
}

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
      slackWebhook: '',
      linearTeam: '',
      dailyCapUsd: 25,
      planGateSensitive: true,
    };
  }
  return invoke<TotaState>('load_app_state');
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

export async function onHarnessEvent(handler: (ev: HarnessEvent) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<HarnessEvent>('tota:harness-event', (event) => handler(event.payload));
}
