import { invoke } from '@tauri-apps/api/core';
import type * as T from './types';

export const api = {
  boot: () => invoke<T.Boot>('boot'),
  saveConfig: (config: T.Config) => invoke<{ saved: boolean; value: T.Config }>('save_config', { config }),
  undoChange: (id: string, message: string) => invoke<void>('undo_change', { id, message }),
  openTerm: (id: string, cols: number, rows: number, again: boolean) => invoke<T.TermShown>('open_term', { id, cols, rows, again }),
  writeTerm: (id: string, key: number, text: string) => invoke<void>('write_term', { id, key, text }),
  resizeTerm: (id: string, cols: number, rows: number) => invoke<void>('resize_term', { id, cols, rows }),
  quickKeys: () => invoke<{ keys: string; taken: boolean }>('quick_keys'),
  wanted: () => invoke<{ run: string } | 'new' | null>('wanted'),
  closeQuick: () => invoke<void>('close_quick'),
  openInWindow: (id: string) => invoke<void>('open_in_window', { id }),
  lookAfter: (id: string, on: boolean) => invoke<void>('look_after', { id, on }),
  picture: (id: string, name: string) => invoke<string>('get_picture', { id, name }),
  shot: (id: string, message: string) => invoke<string>('get_shot', { id, message }),
  page: (id: string, message: string) => invoke<string>('get_page', { id, message }),
  /** Lets a task find out how a project runs. With `auto` only if that is new and safe, or null. */
  setUpProject: (workspace: string, auto = false) => invoke<T.Run | null>('set_up_project', { workspace, auto }),
  saveHowto: (workspace: string, change: Partial<T.HowTo>) => invoke<void>('save_howto', { workspace, change }),
  /** Yes or no to a workflow the project shares, for exactly what was `shown`. Null: that it is gone. A no to the version in use stops it. */
  answerShared: (workspace: string, id: string, shown: T.Workflow | null, yes: boolean) => invoke<void>('answer_shared', { workspace, id, shown, yes }),
  saveSecret: (name: 'slack' | 'linear' | 'jira' | 'gitlab' | 'sentry' | 'calendar', value: string) =>
    invoke<T.Boot['secrets'] & { slackMe?: string }>('save_secret', { name, value }),
  /** Gives tasks Slack's tools, with the token that is already saved. */
  addSlackTools: () => invoke<void>('add_slack_tools'),
  inspectWorkspace: (path: string) => invoke<T.Workspace>('inspect_workspace', { path }),
  pickFolder: () => invoke<string | null>('pick_folder'),
  saveAgentsMd: (path: string, content: string) => invoke<void>('save_agents_md', { path, content }),
  getRun: (id: string) => invoke<T.Run>('get_run', { id }),
  /** `now` and `remove` take one task, `order` a project's whole queue. */
  changeQueue: (op: 'now' | 'remove' | 'order', ids: string[]) => invoke<void>('change_queue', { op, ids }),
  /** Starts these parts of a research in the project's queue. */
  startParts: (id: string, parts: string[]) => invoke<void>('start_parts', { id, parts }),
  savePart: (id: string, part: T.Part) => invoke<void>('save_part', { id, part }),
  removePart: (id: string, part: string) => invoke<void>('remove_part', { id, part }),
  /** Goes on without waiting for the tests or the review. */
  skipStep: (id: string) => invoke<void>('skip_step', { id }),
  start: (req: T.StartRequest) => invoke<T.Run>('start_run', { req }),
  send: (id: string, text: string, edits?: { planFirst: boolean; autopilot: boolean; noAsk: boolean; includeUncommitted: boolean }, pictures: string[] = []) => invoke<void>('send_message', { id, text, edits, pictures }),
  tryAgain: (id: string, model?: string) => invoke<void>('try_again', { id, model }),
  stop: (id: string) => invoke<void>('stop_run', { id }),
  answer: (id: string, gate: string, response: unknown) =>
    invoke<void>('answer_gate', { id, gate, response }),
  setPaused: (paused: boolean) => invoke<void>('set_paused', { paused }),
  /** With `outgoing`, everything a pull request would contain. */
  changes: (id: string, outgoing = false) => invoke<T.Changes>('get_changes', { id, outgoing }),
  runFile: (id: string, tree: string, path: string) => invoke<string>('get_run_file', { id, tree, path }),
  pr: (workspace: string, url: string) => invoke<T.PrView>('get_pr', { workspace, url }),
  prFile: (workspace: string, url: string, sha: string, path: string) => invoke<string>('get_pr_file', { workspace, url, sha, path }),
  postPrReview: (req: { workspace: string; url: string; sha: string; body: string; comments: { path: string; line: number; side: 'RIGHT' | 'LEFT'; body: string }[]; run?: string; proposal?: string }) =>
    invoke<string>('post_pr_review', { req }),
  apply: (id: string, tree: string) => invoke<void>('apply_run', { id, tree }),
  publish: (req: {
    runId: string;
    tree: string;
    title: string;
    body: string;
    draft: boolean;
    reportBack: boolean;
    commits: number;
    base: string;
    pictures: string[];
  }) => invoke<{ pr: T.PullRequest; warning?: string | null }>('publish_run', { req }),
  /** Where a new pull request goes, and which earlier commits of yours go with it. Null when there is one to update. */
  prTarget: (id: string) => invoke<T.PrTarget | null>('pr_target', { id }),
  postReview: (id: string, body: string) => invoke<void>('post_review', { id, body }),
  discard: (id: string) => invoke<void>('discard_run', { id }),
  markSeen: (ids: string[]) => invoke<void>('mark_seen', { ids }),
  archive: (ids: string[], on: boolean) => invoke<void>('archive_runs', { ids, on }),
  remove: (id: string) => invoke<void>('delete_run', { id }),
  /** How far a task that edits goes by itself. It may be working. */
  setAccess: (id: string, access: 'edit' | 'free' | 'auto') => invoke<void>('set_access', { id, autopilot: access === 'auto', noAsk: access !== 'edit' }),
  refreshPrs: () => invoke<void>('refresh_prs'),
  open: (id: string, target: 'editor' | 'terminal' | 'folder', path?: string, line?: number | null) =>
    invoke<void>('open_run', { id, target, path, line }),
  inbox: (workspace: string) => invoke<T.Inbox>('fetch_inbox', { workspace }),
  desk: () => invoke<T.Desk>('get_desk'),
  refreshDesk: () => invoke<void>('refresh_desk'),
  clearPlan: () => invoke<void>('clear_plan'),
  /** Ticks a follow-up off, takes that back, or takes a decision or follow-up away. */
  changeNote: (id: string, op: 'done' | 'open' | 'remove') => invoke<void>('change_note', { id, op }),
  startDeskItem: (key: string) => invoke<T.Run>('start_desk_item', { key }),
  dismissDeskItem: (key: string, away: boolean) => invoke<void>('dismiss_desk_item', { key, away }),
  slackChannels: () => invoke<{ id: string; name: string }[]>('slack_channels'),
  slackPeople: () => invoke<{ id: string; name: string }[]>('slack_people'),
  sendProposal: (id: string, proposal: string, title: string, body: string) => invoke<T.Proposal>('send_proposal', { id, proposal, title, body }),
  dismissProposal: (id: string, proposal: string) => invoke<void>('dismiss_proposal', { id, proposal }),
  day: (date: string) => invoke<T.Day>('get_day', { date }),
  slackReply: (channel: string, thread: string, text: string) =>
    invoke<void>('slack_reply', { channel, thread, text }),
  saveRoutine: (routine: T.Routine) => invoke<void>('save_routine', { routine }),
  deleteRoutine: (id: string) => invoke<void>('delete_routine', { id }),
  runRoutine: (id: string) => invoke<T.Run>('run_routine', { id }),
  activity: () => invoke<T.Activity>('activity'),
  piConfig: () => invoke<T.PiConfig>('get_pi_config'),
  savePiSettings: (provider: string, model: string, thinkingLevel: string) =>
    invoke<void>('save_pi_settings', { provider, model, thinkingLevel }),
  savePiKey: (provider: string, apiKey: string) =>
    invoke<void>('save_pi_api_key', { provider, apiKey }),
  removeProvider: (provider: string) => invoke<void>('remove_pi_provider', { provider }),
  /** Opens the browser and resolves once signed in. */
  signIn: (provider: string) => invoke<void>('pi_sign_in', { provider }),
  cancelSignIn: () => invoke<void>('cancel_pi_sign_in'),
  integrations: () => invoke<T.Integration[]>('list_integrations'),
  /** `auth` replaces the saved secrets; leave it out to keep them. */
  saveIntegration: (
    server: Pick<T.Integration, 'id' | 'name' | 'preset' | 'url' | 'command' | 'enabled'>,
    auth?: { token?: string; env?: Record<string, string> },
  ) => invoke<T.Integration>('save_integration', { server, auth: auth ?? null }),
  removeIntegration: (id: string) => invoke<void>('remove_integration', { id }),
  connectIntegration: (id: string) => invoke<void>('connect_integration', { id }),
  signInIntegration: (id: string) => invoke<void>('sign_in_integration', { id }),
  cancelIntegrationSignIn: (id: string) => invoke<void>('cancel_integration_sign_in', { id }),
  testPi: (provider: string, model: string) =>
    invoke<{ ok: boolean; message: string }>('test_pi_connection', { provider, model }),
};

export const errorText = (e: unknown) => (e instanceof Error ? e.message : String(e));
