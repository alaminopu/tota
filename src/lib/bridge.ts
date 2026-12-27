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

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export async function getHarnessStatus(): Promise<HarnessStatus> {
  if (!isTauriRuntime()) {
    return {
      name: 'pi',
      available: false,
      cwd: '/Users/alamin/Server/Projects/tota',
    };
  }
  return invoke<HarnessStatus>('harness_status');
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
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<HarnessEvent>('tota:harness-event', (event) => handler(event.payload));
}
