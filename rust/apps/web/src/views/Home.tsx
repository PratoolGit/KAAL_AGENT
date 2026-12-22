import { useEffect, useState } from 'react';
import { api } from '../api';
import type { ActivityRow, Conversation, IntegrationRow, TaskRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Panel, Stat, formatTime } from '../components/ui';
import { Icon } from '../icons';

export function HomeView({ boot, navigate, notify }: ViewProps) {
  const [recent, setRecent] = useState<Conversation[]>([]);
  const [tasks, setTasks] = useState<TaskRow[]>([]);
  const [activity, setActivity] = useState<ActivityRow[]>([]);
  const [integrations, setIntegrations] = useState<IntegrationRow[]>([]);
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
    void load<{ queued: number; enabled: boolean }>('/sync/status', setSync);
  }, []);

  const { snapshot, providers, settings } = boot;
  const provider = providers[0];
  const active = tasks.filter((task) => ['running', 'planning', 'pending'].includes(task.status));
  const connected = integrations.filter((row) => row.connected);
  const attention = integrations.filter((row) => !row.connected && row.hasCredential);
  const ready = Boolean(provider);
  const voiceReady = settings.voice.ttsProvider !== 'openai-tts';

  return (
    <div className="stack" style={{ gap: 16 }}>
      <section className="panel reveal" style={{ padding: 20 }}>
        <div className="row" style={{ gap: 18, alignItems: 'center' }}>
          <div className="orb" style={{ width: 54, height: 54 }} aria-hidden="true" />
          <div className="grow">
            <div className="row" style={{ gap: 8 }}>
              <span className="page-title" style={{ fontSize: 17 }}>
                {ready ? 'KAAL is ready' : 'KAAL needs an AI provider'}
              </span>
              <span className="badge green">
                <span className={`dot ${ready ? '' : 'off'}`} />
                {ready ? 'online' : 'offline'}
              </span>
              {active.length > 0 && (
                <span className="badge cyan">
                  <span className="pulse-dot" />
                  {active.length} task{active.length === 1 ? '' : 's'} running
                </span>
              )}
            </div>
            <div className="page-sub" style={{ marginTop: 4 }}>
              {provider
                ? `${provider.name} · ${settings.defaultModel ?? 'automatic routing'} · autonomy ${settings.autonomyLevel}/3`
                : 'Add a provider in Settings to reason, plan and act.'}
              {' · '}
              {voiceReady ? 'voice available' : 'voice needs a key'}
            </div>
          </div>
          <div className="row" style={{ gap: 6 }}>
            <button className="btn primary" onClick={() => navigate('chat')}>
              <Icon name="chat" size={14} /> Ask KAAL
            </button>
            <button className="btn" onClick={() => navigate('live')}>
              <Icon name="live" size={14} /> Talk
            </button>
          </div>
        </div>
      </section>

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
          value={snapshot.automations}
          label="Automations"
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
                  style={{ cursor: 'pointer' }}
                  onClick={() => navigate('tasks')}
                >
                  <div className={`tl-dot ${task.status === 'failed' ? 'fail' : task.status === 'completed' ? 'ok' : 'run'}`} />
                  <div className="grow">
                    <div className="list-title">{task.objective}</div>
                    <div className="list-meta">
                      {task.mode} · {task.status} · {formatTime(task.updatedAt)}
                    </div>
                  </div>
                  <Badge tone={task.status === 'failed' ? 'red' : task.status === 'completed' ? 'green' : 'cyan'}>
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
        <Panel title="Recent conversations" subtitle="Stored locally" tight>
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
                  style={{ cursor: 'pointer' }}
                  onClick={() => navigate('chat')}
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

      <Panel title="Quick checks" subtitle="Verify the pieces you rely on" tight>
        <div className="row">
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
          <span className="hint">
            {sync
              ? `Sync ${sync.enabled ? 'enabled' : 'disabled'} · ${sync.queued} queued.`
              : 'Sync status unavailable.'}{' '}
            Nothing installs automatically — updates are verified first.
          </span>
        </div>
      </Panel>
    </div>
  );
}
