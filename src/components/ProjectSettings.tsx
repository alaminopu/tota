import React, { useState } from 'react';
import { Cpu, Search } from 'lucide-react';
import type { Access, HowTo, ProjectConfig, Workspace } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { LEVELS } from '../lib/desk';
import { isActive, timeAgo } from '../lib/format';
import { retie, shortKey, tied, type Tie } from '../lib/projects';
import { Levels, ROWS } from './Automation';
import { ACCESS } from './Composer';
import Picker from './Picker';
import { radio, radioKeys, SavedInput, Setting, Toggle, useMarker } from './ui';

/** What is true for this project only. Anything not chosen here follows the general settings. */
export default function ProjectSettings({ tota, ws, onOpen, onAutomation, onRemove }: { tota: Tota; ws: Workspace; onOpen: (run: string) => void; onAutomation: () => void; onRemove: () => void }) {
  const c = tota.config!;
  const own: ProjectConfig = c.workspaces[ws.path] ?? { setupCommand: '' };
  const set = (change: Partial<ProjectConfig>) =>
    tota.updateConfig((now) => ({ workspaces: { ...now.workspaces, [ws.path]: { ...now.workspaces[ws.path], setupCommand: now.workspaces[ws.path]?.setupCommand ?? '', ...change } } }));
  const recheck = (ok: boolean) => void (ok && api.refreshDesk().catch(() => {}));
  const { reviews, mentions, ownPrs, issues, errors } = c.desk;
  const general = { reviews, mentions, ownPrs, issues, errors };
  const which = useMarker<HTMLDivElement>();
  const models = tota.pi?.models ?? [];
  const single = c.recentWorkspaces.length < 2;

  const tie = (kind: Tie, title: string, placeholder: string, help: string) => (
    <Setting title={title} help={help}>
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
      <h2>What Tota does by itself here</h2>
      {!c.desk.on && (
        <div className="notice">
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
        <Setting title="Automation" help={own.levels ? 'Chosen for this project.' : ROWS.map((r) => `${r.short}: ${LEVELS.find((l) => l.value === general[r.kind])!.label}`).join(' · ')}>
          <div className="segmented" role="radiogroup" aria-label="Automation" ref={which} onKeyDown={radioKeys}>
            <button {...radio(!own.levels)} onClick={() => void set({ levels: null }).then(recheck)}>
              As everywhere
            </button>
            <button {...radio(!!own.levels)} onClick={() => !own.levels && void set({ levels: general })}>
              Its own
            </button>
          </div>
        </Setting>
        {own.levels && <Levels desk={{ ...general, ...own.levels }} set={(change) => void set({ levels: { ...own.levels!, ...change } }).then(recheck)} />}
        {tota.boot?.platform === 'macos' && (
          <Setting
            title="Run the code when reviewing"
            help={
              c.sandbox
                ? 'Reviews install and start the pull request’s code, try the change and add pictures. It runs in a strict sandbox without your files, keys or settings, but it can use the internet. Only for pull requests from this repository, not from forks.'
                : 'Needs the sandbox. Turn it on in Settings, Safety.'
            }
          >
            <Toggle on={!!own.runReviews && c.sandbox} disabled={!c.sandbox} label="Run the code when reviewing" onChange={(runReviews) => void set({ runReviews })} />
          </Setting>
        )}
        <Setting title="Let Autopilot merge" help="Merges the pull requests Autopilot opened, once their checks pass and any required review is approved. Off, it leaves merging to you.">
          <Toggle on={!!own.autoMerge} label="Let Autopilot merge" onChange={(autoMerge) => void set({ autoMerge })} />
        </Setting>
      </div>

      {(tota.secrets.linear || tota.secrets.jira || tota.secrets.sentry || tota.secrets.slack) && (
        <>
          <h2>Work that belongs here</h2>
          <div className="panel">
            {tota.secrets.linear && tie('team', 'Linear teams', 'ENG, WEB', single ? 'With one project, every team belongs here. Fill this in before you add another.' : 'Their issues show here, and new issues from this project go to its team.')}
            {tota.secrets.jira && tie('jira', 'Jira projects', 'SHOP, WEB', single ? 'With one project here, every Jira project belongs to it. Fill this in before you add another.' : 'Their issues show here, and new issues from this project go to its Jira project.')}
            {tota.secrets.sentry && tie('sentry', 'Sentry projects', 'storefront', single ? 'With one project here, every Sentry project belongs to it. Fill this in before you add another.' : 'Their errors show here. Today also shows urgent ones that nobody has taken.')}
            {tota.secrets.slack && tie('channel', 'Slack channels', '#storefront', single ? 'With one project, every channel belongs here.' : 'Messages from these channels show here. The Tota bot has to be in them.')}
          </div>
        </>
      )}

      <h2>New tasks</h2>
      <div className="panel">
        <Setting title="Code tasks start with" help="You can still change it for each task.">
          <Picker
            below
            className="access"
            label="Code tasks start with"
            value={own.access || 'edit'}
            options={(Object.keys(ACCESS) as Access[]).map((a) => ({ value: a, label: ACCESS[a].label, icon: ACCESS[a].icon, note: ACCESS[a].note.code }))}
            onChange={(access) => void set({ access })}
          />
        </Setting>
        <Setting title="Model" help={own.model ? 'Used for new tasks in this project.' : 'Uses the model from Settings, Agent.'}>
          <Picker
            below
            label="Model"
            value={own.model ?? ''}
            empty={{ label: own.model ?? '', icon: <Cpu size={14} /> }}
            options={[
              { value: '', label: 'As everywhere', icon: <Cpu size={14} /> },
              ...models.map((m) => ({ value: `${m.provider}/${m.model}`, label: m.model, note: m.provider, icon: <Cpu size={14} /> })),
            ]}
            onChange={(model) => void set({ model })}
          />
        </Setting>
        <Setting title="Setup command" help="Runs once in each task’s fresh copy of the project. $TOTA_WORKSPACE is your original folder.">
          <SavedInput className="mono" aria-label="Setup command" placeholder="bun install" value={own.setupCommand} onSave={(setupCommand) => void set({ setupCommand })} />
        </Setting>
      </div>

      <Running tota={tota} ws={ws} setup={own.setupCommand} onSetup={(setupCommand) => void set({ setupCommand })} onOpen={onOpen} />

      <h2>Rules for tasks here</h2>
      <Rules tota={tota} workspace={ws.path} />
      <AgentsMd key={ws.path} tota={tota} ws={ws} />

      <h2>This project</h2>
      <div className="panel">
        <Setting title="Remove from Tota" help="Takes it off your list and stops automatic work here. The folder and its tasks stay.">
          <button className="btn" disabled={tota.runs.some((r) => r.workspace === ws.path && ['queued', 'running', 'waiting'].includes(r.status))} onClick={onRemove}>
            Remove
          </button>
        </Setting>
      </div>
    </div>
  );
}

const FIELDS: { key: 'setup' | 'check' | 'run' | 'url' | 'notes'; title: string; help?: string; hint: string }[] = [
  { key: 'setup', title: 'Install', hint: 'bun install' },
  { key: 'check', title: 'Check', help: 'Tests or a build, to see that a change works.', hint: 'bun run test' },
  { key: 'run', title: 'Start the app', help: '$PORT is a free port, so it never clashes with your own copy.', hint: 'bun run dev --port $PORT' },
  { key: 'url', title: 'Address', help: 'Where the app answers, if it is more than its port.', hint: 'http://localhost:$PORT/admin' },
  { key: 'notes', title: 'Good to know', hint: 'What a newcomer would trip over' },
];
const NOTHING: HowTo = { setup: '', check: '', run: '', url: '', notes: '', at: 0 };
const FIND_OUT = {
  title: 'Find out how to run this project',
  prompt: `Find out how this project is installed, checked and run, so that later tasks can do it right away.

Read its documentation and scripts, then really do it here: install it, run the quickest check that means something, and if it has an app or server, start that with serve and see that it answers. Then call save_project_notes with the commands that worked, and note what a newcomer would trip over.

Don't change any files of the project. If something can't work here, for example because it needs a password or a service, say what is missing.`,
};

/** What tasks know about running this project. */
function Running({ tota, ws, setup, onSetup, onOpen }: { tota: Tota; ws: Workspace; setup: string; onSetup: (command: string) => void; onOpen: (run: string) => void }) {
  const h = tota.howto[ws.path] ?? NOTHING;
  const known = FIELDS.some((f) => h[f.key]);
  const busy = tota.runs.find((r) => r.workspace === ws.path && r.title === FIND_OUT.title && isActive(r.status));
  const by = tota.runs.find((r) => r.id === h.runId);
  const save = (change: Partial<HowTo>) => void tota.attempt(() => api.saveHowto(ws.path, change));
  return (
    <>
      <h2>How to run it</h2>
      <div className="panel how-to">
        <Setting
          title={known ? (h.runId ? 'Found out by Tota' : 'Written by you') : 'Not known yet'}
          help={known ? 'Every task here starts with this, and corrects it when something changed.' : 'Tasks note what works as they go. Or let Tota install, check and start the project now, in a separate copy.'}
        >
          <span className="btns">
            {by && !busy && (
              <button className="link-btn" onClick={() => onOpen(by.id)}>
                {timeAgo(h.at)}
              </button>
            )}
            {busy ? (
              <button className="btn" onClick={() => onOpen(busy.id)}>
                Finding out…
              </button>
            ) : (
              <button className={`btn ${known ? '' : 'primary'}`} disabled={!ws.isGit} onClick={() => void tota.attempt(async () => onOpen((await api.start({ ...FIND_OUT, mode: 'code', workspace: ws.path })).id))}>
                <Search size={13} />
                {known ? 'Check again' : 'Find out'}
              </button>
            )}
          </span>
        </Setting>
        {FIELDS.map((f) => (
          <Setting key={f.key} title={f.title} help={f.help}>
            <SavedInput long={f.key === 'notes'} className={f.key === 'notes' ? '' : 'mono'} aria-label={f.title} placeholder={known ? '' : f.hint} value={h[f.key]} onSave={(text) => save({ [f.key]: text })} />
          </Setting>
        ))}
        {h.setup && h.setup !== setup && (
          <Setting title="Install in every new copy" help={setup ? `Replaces your setup command, ${setup}` : 'Tasks then start with everything installed, instead of doing it themselves.'}>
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
          <Setting key={m.id} title={m.rule}>
            <button className="btn" onClick={() => void tota.updateConfig((c) => ({ memory: c.memory.filter((x) => x.id !== m.id) }))}>
              Remove
            </button>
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
      <h2>AGENTS.md</h2>
      <p className="dim">Project instructions, stored in the repository. Tasks see them once they are committed.</p>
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
