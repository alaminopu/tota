import React, { useState } from 'react';
import {
  BookOpen, Bug, CircleDot, CircleHelp, Code2, Cpu, FlaskConical, Folder, FolderMinus, GitMerge, HeartHandshake, Globe, Lightbulb, Package, PenLine, Play, Plus, PowerOff, ScrollText, Search, Sparkles, Terminal, Trash2, Workflow, Zap, type LucideIcon,
} from 'lucide-react';
import type { Access, HowTo, ProjectConfig, Workspace } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { CLAUDE_CODE, CLAUDE_MODELS, modelName } from '../lib/agent';
import { api } from '../lib/api';
import { LEVELS } from '../lib/desk';
import { isActive, timeAgo } from '../lib/format';
import { USUAL, usualOf } from '../lib/flow';
import { retie, shortKey, tied, type Tie } from '../lib/projects';
import { LEVEL_MARKS, Levels, ROWS } from './Automation';
import { ACCESS, FlowPicker } from './Composer';
import Logo from './Logo';
import { Act, Bits, Head, Hint, type Tone } from './marks';
import Picker from './Picker';
import SharedWorkflows from './Shared';
import { radio, radioKeys, SavedInput, Setting, Tile, Toggle, useMarker } from './ui';

const TIED: Record<Tie, string> = { team: 'linear', jira: 'jira', sentry: 'sentry', channel: 'slack' };

/** What is true for this project only. Anything not chosen here follows the general settings. */
/** Every model that can be used now. */
export const modelOptions = (tota: Tota) => [
  ...(tota.pi?.claudeCode.signedIn ? CLAUDE_MODELS.map((m) => ({ value: `${CLAUDE_CODE}/${m}`, label: modelName(m), note: 'Claude Code', icon: <Terminal size={14} /> })) : []),
  ...(tota.pi?.models ?? []).map((m) => ({ value: `${m.provider}/${m.model}`, label: m.model, note: m.provider, icon: <Cpu size={14} /> })),
];

export default function ProjectSettings({ tota, ws, onOpen, onAutomation, onRemove }: { tota: Tota; ws: Workspace; onOpen: (run: string) => void; onAutomation: () => void; onRemove: () => void }) {
  const c = tota.config!;
  const own: ProjectConfig = c.workspaces[ws.path] ?? { setupCommand: '' };
  const set = (change: Partial<ProjectConfig>) =>
    tota.updateConfig((now) => ({ workspaces: { ...now.workspaces, [ws.path]: { ...now.workspaces[ws.path], setupCommand: now.workspaces[ws.path]?.setupCommand ?? '', ...change } } }));
  const recheck = (ok: boolean) => void (ok && api.refreshDesk().catch(() => {}));
  const { reviews, mentions, ownPrs, issues, errors } = c.desk;
  const general = { reviews, mentions, ownPrs, issues, errors };
  const which = useMarker<HTMLDivElement>();
  const single = c.recentWorkspaces.length < 2;

  const tie = (kind: Tie, title: string, placeholder: string, more: string) => (
    <Setting icon={<Logo id={TIED[kind]} name={title} size={30} />} title={title} more={more}>
      <SavedInput
        className="mono"
        aria-label={title}
        placeholder={placeholder}
        value={tied(c.desk.projects, ws.path, kind).map(shortKey).join(', ')}
        onSave={async (text) => {
          const { moved } = retie(tota.config!.desk.projects, ws.path, kind, text);
          const ok = await tota.updateConfig((now) => ({ desk: { ...now.desk, projects: retie(now.desk.projects, ws.path, kind, text).homes } }));
          if (ok && moved.length) tota.say(`${moved.map(shortKey).join(', ')} moved here from another project`);
          recheck(ok);
          if (ok && kind === 'channel' && text.trim()) {
            const all = await api.slackChannels().catch(() => null);
            const gone = all ? tied(tota.latest()!.desk.projects, ws.path, kind).filter((k) => !all.some((x) => `#${x.name}` === k)) : [];
            if (gone.length) tota.say(`Slack has no public channel ${gone.join(', ')}. Check the name`, true);
          }
          if (ok) void tota.refreshInbox().catch(() => {});
        }}
      />
    </Setting>
  );

  return (
    <div className="settings">
      <Head icon={Zap} tone="violet">What Tota does by itself here</Head>
      {!c.desk.on && (
        <div className="notice">
          <Tile icon={PowerOff} tone="amber" />
          <div>
            <strong>Tota isn’t starting work by itself</strong>
            <div>Your choices here apply once you turn that on.</div>
          </div>
          <button className="btn" onClick={onAutomation}>
            Automation settings
          </button>
        </div>
      )}
      <div className="panel">
        <Setting
          icon={Zap}
          tone="violet"
          title="Automation"
          help={
            own.levels ? undefined : (
              <Bits>
                {ROWS.map((r) => {
                  const level = LEVELS.find((l) => l.value === general[r.kind])!;
                  const { icon: Level, tone } = LEVEL_MARKS[level.value];
                  return (
                    <span key={r.kind} className="bit pair" title={`${r.short}: ${level.label}`} role="img" aria-label={`${r.short}: ${level.label}`}>
                      <r.icon size={13} className={`ink-${r.tone}`} />
                      <Level size={12} className={`ink-${tone || 'plain'}`} />
                    </span>
                  );
                })}
              </Bits>
            )
          }
        >
          <div className="segmented" role="radiogroup" aria-label="Automation" ref={which} onKeyDown={radioKeys}>
            <button {...radio(!own.levels)} onClick={() => void set({ levels: null }).then(recheck)}>
              As everywhere
            </button>
            <button {...radio(!!own.levels)} onClick={() => !own.levels && void set({ levels: general })}>
              Its own
            </button>
          </div>
        </Setting>
        {own.levels && (
          <Levels
            desk={{ ...general, ...own.levels }}
            set={(change) => void set({ levels: { ...own.levels!, ...change } }).then(recheck)}
            notes={own.notes}
            onNotes={(n) => void set({ notes: { ...own.notes, ...n } })}
            about="For this project, on top of the instructions in Settings, Automation."
          />
        )}
        {own.levels &&
          ([['issues', CircleDot, 'amber', USUAL], ['errors', Bug, 'coral', 'bug']] as const).map(([kind, icon, tone, usual]) => (
            <Setting key={kind} icon={icon} tone={tone} title={`Workflow for ${kind}`}>
              <FlowPicker usual tota={tota} path={ws.path} label={`Workflow for ${kind}`} value={own.workflows?.[kind] || c.desk.workflows?.[kind] || usual} onChange={(id) => void set({ workflows: { ...own.workflows, [kind]: id } })} />
            </Setting>
          ))}
        {tota.boot?.platform === 'macos' && (
          <Setting
            icon={Play}
            tone="blue"
            title="Run the code when reviewing"
            help={c.sandbox ? 'Tries the change and adds pictures' : 'Needs the sandbox. Turn it on in Settings, Limits.'}
            more={
              c.sandbox
                ? 'Reviews install and start the pull request’s code, try the change and add pictures. It runs in a strict sandbox without your files, keys or settings, but it can use the internet. Only for pull requests from this repository, not from forks.'
                : undefined
            }
          >
            <Toggle on={!!own.runReviews && c.sandbox} disabled={!c.sandbox} label="Run the code when reviewing" onChange={(runReviews) => void set({ runReviews })} />
          </Setting>
        )}
        <Setting icon={HeartHandshake} tone="sage" title="Look after pull requests" more="For the pull requests Tota opens here from now on. It checks them every two minutes, fixes failing checks, takes up review comments, pushes and replies in your name. Reviewers resolve their own comments. You can also turn it on or off for one pull request in its task.">
          <Toggle on={!!own.lookAfter} label="Look after pull requests" onChange={(lookAfter) => void set({ lookAfter })} />
        </Setting>
        <Setting icon={GitMerge} tone="violet" title="Let Autopilot merge" more="Merges the pull requests Autopilot opened, once their checks pass and any required review is approved. Off, it leaves merging to you.">
          <Toggle on={!!own.autoMerge} label="Let Autopilot merge" onChange={(autoMerge) => void set({ autoMerge })} />
        </Setting>
      </div>

      {(tota.secrets.linear || tota.secrets.jira || tota.secrets.sentry || tota.secrets.slack) && (
        <>
          <Head icon={Workflow} tone="blue">Work that belongs here</Head>
          <div className="panel">
            {tota.secrets.linear && tie('team', 'Linear teams', 'ENG, WEB', single ? 'With one project, every team belongs here. Fill this in before you add another.' : 'Their issues show here, and new issues from this project go to its team.')}
            {tota.secrets.jira && tie('jira', 'Jira projects', 'SHOP, WEB', single ? 'With one project here, every Jira project belongs to it. Fill this in before you add another.' : 'Their issues show here, and new issues from this project go to its Jira project.')}
            {tota.secrets.sentry && tie('sentry', 'Sentry projects', 'storefront', single ? 'With one project here, every Sentry project belongs to it. Fill this in before you add another.' : 'Their errors show here. Today also shows urgent ones that nobody has taken.')}
            {tota.secrets.slack && tie('channel', 'Slack channels', '#storefront', single ? 'With one project, every channel belongs here.' : 'Messages for you in these channels show here. The Tota bot has to be in them.')}
          </div>
        </>
      )}

      <Head icon={Plus} tone="sage">New tasks</Head>
      <div className="panel">
        <Setting icon={Code2} tone="blue" title="Code tasks start with">
          <Picker
            below
            className="access"
            label="Code tasks start with"
            value={own.access || 'edit'}
            options={(Object.keys(ACCESS) as Access[]).map((a) => ({ value: a, label: ACCESS[a].label, icon: ACCESS[a].icon, note: ACCESS[a].note.code }))}
            onChange={(access) => void set({ access })}
          />
        </Setting>
        <Setting icon={Workflow} tone="sage" title="Workflow" more="What a new task goes through before its pull request. You choose another for a single task in its box, and change the workflows in Settings, Workflows.">
          <FlowPicker tota={tota} path={ws.path} label="Workflow" value={usualOf(c, ws.path, tota.shared?.[ws.path]?.agreed)} onChange={(workflow) => void set({ workflow })} />
        </Setting>
        <Setting icon={Cpu} tone="violet" title="Model">
          <Picker
            below
            label="Model"
            value={own.model ?? ''}
            empty={{ label: own.model ?? '', icon: <Cpu size={14} /> }}
            options={[
              { value: '', label: 'As everywhere', icon: <Cpu size={14} /> },
              ...modelOptions(tota),
            ]}
            onChange={(model) => void set({ model })}
          />
        </Setting>
        <Setting icon={Terminal} tone="amber" title="Setup command" more="Your own command for each task’s fresh copy, instead of the install command below. $TOTA_WORKSPACE is your original folder.">
          <SavedInput className="mono" aria-label="Setup command" placeholder="bun install" value={own.setupCommand} onSave={(setupCommand) => void set({ setupCommand })} />
        </Setting>
      </div>

      <SharedWorkflows tota={tota} path={ws.path} />

      <Running tota={tota} ws={ws} setup={own.setupCommand} onSetup={(setupCommand) => void set({ setupCommand })} onOpen={onOpen} />

      <Head icon={ScrollText} tone="sage">Rules for tasks here</Head>
      <Rules tota={tota} workspace={ws.path} />
      <AgentsMd key={ws.path} tota={tota} ws={ws} />

      <Head icon={Folder} tone="coral">This project</Head>
      <div className="panel">
        <Setting icon={FolderMinus} tone="coral" title="Remove from Tota" help="The folder and its tasks stay" more="Takes it off your list and stops automatic work here.">
          <button className="btn" disabled={tota.runs.some((r) => r.workspace === ws.path && ['queued', 'running', 'waiting'].includes(r.status))} onClick={onRemove}>
            Remove
          </button>
        </Setting>
      </div>
    </div>
  );
}

const FIELDS: { key: 'setup' | 'check' | 'run' | 'url' | 'notes'; icon: LucideIcon; tone: Tone; title: string; help?: string; hint: string }[] = [
  { key: 'setup', icon: Package, tone: 'amber', title: 'Install', hint: 'bun install' },
  { key: 'check', icon: FlaskConical, tone: 'sage', title: 'Check', help: 'Tests or a build, to see that a change works.', hint: 'bun run test' },
  { key: 'run', icon: Play, tone: 'blue', title: 'Start the app', help: '$PORT is a free port, so it never clashes with your own copy.', hint: 'bun run dev --port $PORT' },
  { key: 'url', icon: Globe, tone: 'violet', title: 'Address', help: 'Where the app answers, if it is more than its port.', hint: 'http://localhost:$PORT/admin' },
  { key: 'notes', icon: Lightbulb, tone: 'amber', title: 'Good to know', hint: 'What a newcomer would trip over' },
];
const NOTHING: HowTo = { setup: '', check: '', run: '', url: '', notes: '', at: 0 };
/** What tasks know about running this project. */
function Running({ tota, ws, setup, onSetup, onOpen }: { tota: Tota; ws: Workspace; setup: string; onSetup: (command: string) => void; onOpen: (run: string) => void }) {
  const h = tota.howto[ws.path] ?? NOTHING;
  // The sandbox holds what it does, so nobody has to agree to it first.
  const boxed = tota.boot?.platform === 'macos' && tota.config!.sandbox;
  const known = FIELDS.some((f) => h[f.key]);
  const busy = tota.runs.find((r) => r.workspace === ws.path && r.setsUp && isActive(r.status));
  const by = tota.runs.find((r) => r.id === h.runId);
  const save = (change: Partial<HowTo>) => void tota.attempt(() => api.saveHowto(ws.path, change));
  return (
    <>
      <Head icon={Play} tone="blue">How to run it</Head>
      <div className="panel how-to">
        <Setting
          icon={known ? (h.runId ? Sparkles : PenLine) : CircleHelp}
          tone={known ? 'sage' : 'amber'}
          title={known ? (h.runId ? 'Found out by Tota' : 'Written by you') : 'Not known yet'}
          more={known ? 'Every task here starts with this, and corrects it when something changed.' : 'Tota can install, check and start the project now in a separate copy, and remember how.'}
        >
          <span className="btns">
            {by && !busy && (
              <button className="link-btn" onClick={() => onOpen(by.id)}>
                {timeAgo(h.at)}
              </button>
            )}
            {busy ? (
              <button className="btn" onClick={() => onOpen(busy.id)}>
                Setting up…
              </button>
            ) : (
              <button className={`btn ${known ? '' : 'primary'}`} disabled={!ws.isGit} onClick={() => void tota.attempt(async () => onOpen((await api.setUpProject(ws.path))!.id))}>
                <Search size={13} />
                {known ? 'Check again' : 'Set up'}
              </button>
            )}
          </span>
        </Setting>
        {FIELDS.map((f) => (
          <Setting key={f.key} icon={f.icon} tone={f.tone} title={f.title} more={f.key === 'setup' && boxed && !setup ? 'Runs by itself in each task’s fresh copy.' : f.help}>
            <SavedInput long={f.key === 'notes'} className={f.key === 'notes' ? '' : 'mono'} aria-label={f.title} placeholder={known ? '' : f.hint} value={h[f.key]} onSave={(text) => save({ [f.key]: text })} />
          </Setting>
        ))}
        {!boxed && h.setup && h.setup !== setup && (
          <Setting icon={Package} tone="amber" title="Install in every new copy" help={setup ? `Replaces your setup command, ${setup}` : 'Tasks then start with everything installed, instead of doing it themselves.'}>
            <button className="btn" onClick={() => onSetup(h.setup)}>
              Use as setup command
            </button>
          </Setting>
        )}
      </div>
    </>
  );
}

/** Rules for one project, or for all of them without `workspace`. */
export function Rules({ tota, workspace = '' }: { tota: Tota; workspace?: string }) {
  const [rule, setRule] = useState('');
  const { memory } = tota.config!;
  const everywhere = workspace ? memory.filter((m) => !m.workspace).length : 0;
  return (
    <div className="panel">
      {memory
        .filter((m) => (m.workspace || '') === workspace)
        .map((m) => (
          <Setting key={m.id} icon={ScrollText} tone="sage" title={m.rule}>
            <Act icon={Trash2} tone="coral" name="Remove this rule" onClick={() => void tota.updateConfig((c) => ({ memory: c.memory.filter((x) => x.id !== m.id) }))} />
          </Setting>
        ))}
      <form
        className="panel-foot"
        onSubmit={async (e) => {
          e.preventDefault();
          const next = { id: `m-${Date.now()}`, rule: rule.trim(), workspace, createdAt: Date.now() };
          if (next.rule && (await tota.updateConfig((c) => ({ memory: [...c.memory, next] })))) setRule('');
        }}
      >
        <input className="field" aria-label="New rule" placeholder="Always add a test with a bug fix" value={rule} onChange={(e) => setRule(e.target.value)} />
        <button className="btn" disabled={!rule.trim()}>
          <Plus size={14} />
          Add rule
        </button>
      </form>
      {everywhere > 0 && <p className="panel-note">{everywhere === 1 ? '1 more rule applies' : `${everywhere} more rules apply`} to every project. See Settings, Rules.</p>}
    </div>
  );
}

function AgentsMd({ tota, ws }: { tota: Tota; ws: Workspace }) {
  const [agents, setAgents] = useState(ws.agentsMd ?? '');
  return (
    <>
      <Head icon={BookOpen} tone="blue">
        AGENTS.md
        <Hint about="AGENTS.md">Project instructions, stored in the repository. Tasks see them once they are committed.</Hint>
      </Head>
      <textarea className="field mono" aria-label="AGENTS.md" rows={12} value={agents} onChange={(e) => setAgents(e.target.value)} />
      <div className="btns end">
        <button
          className="btn primary"
          disabled={agents === ws.agentsMd}
          onClick={() =>
            void tota.attempt(async () => {
              await api.saveAgentsMd(ws.path, agents);
              await tota.refreshWorkspace();
            }, 'AGENTS.md saved')
          }
        >
          Save AGENTS.md
        </button>
      </div>
    </>
  );
}
