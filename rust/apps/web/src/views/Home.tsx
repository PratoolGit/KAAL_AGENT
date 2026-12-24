import { useEffect, useState } from 'react';
import { api } from '../api';
import type { ActivityRow, AutomationRow, Conversation, IntegrationRow, TaskRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Panel, Stat, formatTime } from '../components/ui';
import { Icon } from '../icons';

const QUICK_ACTIONS = [
  {
    title: 'Research & compare',
    sub: 'Multi-step report with trade-offs',
    prompt: 'Research and compare the best options for ',
  },
  {
    title: 'Plan a project',
    sub: 'Break down goals into actionable steps',
    prompt: 'Help me plan a clear step-by-step roadmap for ',
  },
  {
    title: 'Review my inbox',
    sub: 'Summarize unread emails & action items',
    prompt: 'Check my recent emails and summarize urgent messages and follow-ups.',
  },
  {
    title: 'Organize notes',
    sub: 'Save key facts into long-term memory',
    prompt: 'Save the following key facts into my memory: ',
  },
];

export function HomeView({
  boot,
  navigate,
  openConversation,
  startChatWithPrompt,
  approvals,
  decideApproval,
  notify,
}: ViewProps) {
  const [recent, setRecent] = useState<Conversation[]>([]);
  const [tasks, setTasks] = useState<TaskRow[]>([]);
  const [activity, setActivity] = useState<ActivityRow[]>([]);
  const [integrations, setIntegrations] = useState<IntegrationRow[]>([]);
  const [automations, setAutomations] = useState<AutomationRow[]>([]);
  const [voiceStatus, setVoiceStatus] = useState<{ localAvailable?: boolean; openaiConfigured?: boolean } | null>(null);
  const [sync, setSync] = useState<{ queued: number; enabled: boolean } | null>(null);

  useEffect(() => {
    const load = <T,>(path: string, apply: (data: T) => void) =>
      api
        .get<T>(path)
        .then(apply)
        .catch(() => undefined);
    void load<{ conversations: Conversation[] }>('/conversations?limit=5', (data) =>
      setRecent(data.conversations),
    );
    void load<{ tasks: TaskRow[] }>('/tasks?limit=6', (data) => setTasks(data.tasks));
    void load<{ executions: ActivityRow[] }>('/activity?limit=8', (data) =>
      setActivity(data.executions),
    );
    void load<{ configured: IntegrationRow[] }>('/integrations', (data) =>
      setIntegrations(data.configured),
    );
    void load<{ automations: AutomationRow[] }>('/automations', (data) =>
      setAutomations(data.automations),
    );
    void load<{ local?: { available: boolean }; openai?: boolean }>('/voice/status', (data) =>
      setVoiceStatus({ localAvailable: data.local?.available, openaiConfigured: data.openai }),
    );
    void load<{ queued: number; enabled: boolean }>('/sync/status', setSync);
  }, []);

  const { snapshot, providers, settings } = boot;
  const provider = providers[0];
  const active = tasks.filter((task) => ['running', 'planning', 'pending', 'awaiting_approval'].includes(task.status));
  const connected = integrations.filter((row) => row.connected);
  const attention = integrations.filter((row) => !row.connected && row.hasCredential);
  const scheduled = automations.filter((job) => job.enabled);
  const ready = Boolean(provider);
  const voiceSummary =
    settings.voice.ttsProvider !== 'openai-tts'
      ? 'system voice ready'
      : voiceStatus?.openaiConfigured
        ? 'OpenAI voice ready'
        : 'voice needs key';

  const greeting = (() => {
    const hour = new Date().getHours();
    if (hour < 12) return 'Good morning';
    if (hour < 18) return 'Good afternoon';
    return 'Good evening';
  })();

  return (
    <div className="stack" style={{ gap: 16 }}>
      <section className="panel reveal" style={{ padding: 20 }}>
        <div className="row" style={{ gap: 18, alignItems: 'center', flexWrap: 'wrap' }}>
          <div className="orb" style={{ width: 52, height: 52 }} aria-hidden="true" />
          <div className="grow" style={{ minWidth: 200 }}>
            <div className="row" style={{ gap: 8, flexWrap: 'wrap' }}>
              <span className="page-title" style={{ fontSize: 17 }}>
                {ready ? `${greeting} — KAAL is ready` : 'Connect an AI provider to begin'}
              </span>
              <span className={`badge ${ready ? 'green' : 'amber'}`}>
                <span className={`dot ${ready ? '' : 'off'}`} />
                {ready ? 'online' : 'setup needed'}
              </span>
              {active.length > 0 && (
                <span className="badge cyan">
                  <span className="pulse-dot" />
                  {active.length} active
                </span>
              )}
            </div>
            <div className="page-sub" style={{ marginTop: 4 }}>
              {provider
                ? `${provider.name} · ${settings.defaultModel ?? 'automatic routing'} · autonomy ${settings.autonomyLevel}/3`
                : 'Add a provider in Settings or run Setup to reason, plan and act.'}
              {' · '}
              {voiceSummary}
              {voiceStatus?.localAvailable ? ' · local Whisper ready' : ''}
            </div>
          </div>
          <div className="row" style={{ gap: 8 }}>
            <button className="btn" onClick={() => navigate('live')}>
              <Icon name="live" size={14} /> Live Talk
            </button>
            <button className="btn primary" onClick={() => navigate('chat')}>
              <Icon name="chat" size={14} /> Ask KAAL
            </button>
          </div>
        </div>
      </section>

      {approvals.length > 0 && (
        <section className="approval-card reveal">
          <div className="row between" style={{ flexWrap: 'wrap', gap: 10 }}>
            <div className="row" style={{ gap: 8 }}>
              <Icon name="alert" size={16} />
              <span className="approval-card-title">
                {approvals.length} action{approvals.length === 1 ? '' : 's'} waiting for your approval
              </span>
            </div>
            <div className="row" style={{ gap: 6 }}>
              <button
                className="btn small"
                onClick={() => void decideApproval(approvals[0]!.id, 'deny')}
              >
                Deny first
              </button>
              <button
                className="btn primary small"
                onClick={() => void decideApproval(approvals[0]!.id, 'approve')}
              >
                Approve: {approvals[0]!.tool}
              </button>
              <button className="btn small" onClick={() => navigate('tasks')}>
                Review all
              </button>
            </div>
          </div>
        </section>
      )}

      <div className="grid cols-4 stagger">
        {QUICK_ACTIONS.map((item) => (
          <button
            key={item.title}
            type="button"
            className="quick-action"
            onClick={() => startChatWithPrompt(item.prompt)}
          >
            <span className="quick-action-title">{item.title}</span>
            <span className="quick-action-sub">{item.sub}</span>
          </button>
        ))}
      </div>

      <div className="grid cols-5 stagger">
        <Stat value={snapshot.tools} label="Tools" hint="Agent-callable" />
        <Stat value={snapshot.memories} label="Memories" hint="Searchable locally" />
        <Stat
          value={connected.length}
          label="Integrations"
          hint={
            attention.length
              ? `${attention.length} need attention`
              : integrations.length
                ? 'all verified'
                : 'none connected'
          }
        />
        <Stat value={tasks.length} label="Tasks" hint={`${active.length} active`} />
        <Stat
          value={scheduled.length}
          label="Scheduled"
          hint={snapshot.schedulerRunning ? 'scheduler live' : 'scheduler paused'}
        />
      </div>

      <div className="grid cols-2">
        <Panel
          title="Active work"
          subtitle="Tasks the agent is running or waiting on"
          actions={
            <button className="btn small" onClick={() => navigate('tasks')}>
              All tasks
            </button>
          }
          tight
        >
          {active.length === 0 && tasks.length === 0 ? (
            <Empty title="No tasks yet" icon="tasks">
              Ask KAAL for something multi-step and the plan, steps and checkpoints appear here.
            </Empty>
          ) : (
            <div className="list">
              {(active.length > 0 ? active : tasks).slice(0, 4).map((task) => (
                <button
                  key={task.id}
                  className="list-row"
                  style={{ cursor: 'pointer', textAlign: 'left' }}
                  onClick={() => navigate('tasks')}
                >
                  <div className={`tl-dot ${task.status === 'failed' ? 'fail' : task.status === 'completed' ? 'ok' : 'run'}`} />
                  <div className="grow">
                    <div className="list-title">{task.objective}</div>
                    <div className="list-meta">
                      {task.mode} · {task.status} · {formatTime(task.updatedAt)}
                    </div>
                  </div>
                  <Badge tone={task.status === 'failed' ? 'red' : task.status === 'completed' ? 'green' : task.status === 'awaiting_approval' ? 'amber' : 'cyan'}>
                    {task.status}
                  </Badge>
                </button>
              ))}
            </div>
          )}
        </Panel>

        <Panel
          title="Integrations"
          subtitle="Only verified connections expose agent tools"
          actions={
            <button className="btn small" onClick={() => navigate('integrations')}>
              Manage
            </button>
          }
          tight
        >
          {connected.length === 0 ? (
            <Empty title="Nothing connected" icon="integrations">
              Gmail, Calendar, GitHub, Drive, databases and more — one sign-in each.
            </Empty>
          ) : (
            <div className="list">
              {connected.slice(0, 4).map((row) => (
                <div className="list-row" key={row.id}>
                  <div className="icon-tile" style={{ width: 26, height: 26 }}>
                    <Icon name="check" size={12} />
                  </div>
                  <div className="grow">
                    <div className="list-title">{row.name}</div>
                    <div className="list-meta">
                      {row.actions.length} agent actions · checked {formatTime(row.lastCheckedAt)}
                    </div>
                  </div>
                  <span className="badge green">connected</span>
                </div>
              ))}
              {attention.length > 0 && (
                <div className="banner">
                  <Icon name="x" size={15} />
                  <span>
                    {attention.map((row) => row.name).join(', ')} needs re-authentication.
                  </span>
                </div>
              )}
            </div>
          )}
        </Panel>
      </div>

      <div className="grid cols-2">
        <Panel title="Recent conversations" subtitle="Jump straight back into any thread" tight>
          {recent.length === 0 ? (
            <Empty title="No conversations yet" icon="chat">
              Your first chat will appear here.
            </Empty>
          ) : (
            <div className="list">
              {recent.map((conversation) => (
                <button
                  key={conversation.id}
                  className="list-row"
                  style={{ cursor: 'pointer', textAlign: 'left' }}
                  onClick={() => openConversation(conversation.id)}
                >
                  <Icon name="chat" size={15} />
                  <div className="grow">
                    <div className="list-title">{conversation.title}</div>
                    <div className="list-meta">
                      {conversation.messageCount} messages · {formatTime(conversation.updatedAt)}
                    </div>
                  </div>
                  <Badge tone={conversation.model ? 'violet' : 'default'}>
                    {conversation.model ?? 'auto'}
                  </Badge>
                </button>
              ))}
            </div>
          )}
        </Panel>

        <Panel
          title="Recent activity"
          subtitle="Agent actions and security events"
          actions={
            <button className="btn small" onClick={() => navigate('activity')}>
              Open
            </button>
          }
          tight
        >
          {activity.length === 0 ? (
            <Empty title="No activity yet" icon="activity">
              Tool calls, approvals and task outcomes are recorded here.
            </Empty>
          ) : (
            <div className="timeline">
              {activity.map((row) => (
                <div className="tl-item" key={row.id}>
                  <span className={`tl-dot ${row.success ? 'ok' : 'fail'}`} />
                  <div className="tl-title">{row.summary}</div>
                  <div className="tl-body">
                    {row.kind} · {formatTime(row.createdAt)}
                  </div>
                </div>
              ))}
            </div>
          )}
        </Panel>
      </div>

      <Panel title="System & quick checks" subtitle="Verify sync, scheduler and updates" tight>
        <div className="row" style={{ flexWrap: 'wrap' }}>
          <button
            className="btn small"
            onClick={() =>
              void api
                .post('/sync/now')
                .then(() => notify('Sync pass finished'))
                .catch((error: Error) => notify(error.message, 'error'))
            }
          >
            <Icon name="refresh" size={14} /> Run sync pass
          </button>
          <button
            className="btn small"
            onClick={() =>
              void api
                .post('/updates/check')
                .then((result) => {
                  const update = (result as { update?: { version: string } }).update;
                  notify(update ? `Update ${update.version} available` : 'KAAL is up to date');
                })
                .catch((error: Error) => notify(error.message, 'error'))
            }
          >
            <Icon name="upload" size={14} /> Check for updates
          </button>
          <button className="btn small" onClick={() => navigate('automations')}>
            <Icon name="automations" size={14} /> {scheduled.length} scheduled
          </button>
          <span className="hint">
            {sync
              ? `Sync ${sync.enabled ? 'enabled' : 'disabled'} · ${sync.queued} queued.`
              : 'Sync status unavailable.'}{' '}
            Updates are Ed25519-verified before install.
          </span>
        </div>
      </Panel>
    </div>
  );
}
