import { useEffect, useRef, useState } from 'react';
import { api } from '../api';
import type { ActivityRow, AutomationRow, Conversation, IntegrationRow, TaskRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, SkeletonRows, formatTime } from '../components/ui';
import { KaalOrb } from '../components/KaalOrb';
import { Icon } from '../icons';

const PROMPTS = [
  {
    icon: 'globe',
    label: 'Summarize unread emails',
    desc: 'Scan inbox for urgent messages & action items',
    text: 'Check my recent emails and summarize urgent messages and action items.',
    mode: 'execute' as const,
  },
  {
    icon: 'sparkles',
    label: 'Research & compare',
    desc: 'Synthesize options with clear trade-offs',
    text: 'Research and compare the best options for ',
    mode: 'ask' as const,
  },
  {
    icon: 'layers',
    label: 'Plan a roadmap',
    desc: 'Break a complex goal into executable phases',
    text: 'Create a structured step-by-step plan for ',
    mode: 'plan' as const,
  },
  {
    icon: 'tasks',
    label: 'Review active tasks',
    desc: 'Audit recent runs, errors & next actions',
    text: 'Summarize my recent tasks, failures, and recommended next steps.',
    mode: 'execute' as const,
  },
];

const QUICK_LAUNCH = [
  { key: 'chat' as const, label: 'AI Workspace', icon: 'chat' },
  { key: 'live' as const, label: 'Live Talk', icon: 'live' },
  { key: 'automations' as const, label: 'Automations', icon: 'automations' },
  { key: 'integrations' as const, label: 'Integrations', icon: 'integrations' },
  { key: 'memory' as const, label: 'Memory', icon: 'memory' },
];

export function HomeView({
  boot,
  navigate,
  openConversation,
  startChatWithPrompt,
  approvals,
  decideApproval,
}: ViewProps) {
  const [recent, setRecent] = useState<Conversation[]>([]);
  const [tasks, setTasks] = useState<TaskRow[]>([]);
  const [activity, setActivity] = useState<ActivityRow[]>([]);
  const [integrations, setIntegrations] = useState<IntegrationRow[]>([]);
  const [automations, setAutomations] = useState<AutomationRow[]>([]);
  const [voiceStatus, setVoiceStatus] = useState<{ localAvailable?: boolean; openaiConfigured?: boolean } | null>(null);
  const [loading, setLoading] = useState(true);
  const [command, setCommand] = useState('');
  const [mode, setMode] = useState<'ask' | 'plan' | 'execute' | 'autonomous'>(boot.settings.agentMode);
  const commandInputRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    let done = 0;
    const finish = () => {
      done += 1;
      if (done >= 4) setLoading(false);
    };
    const load = <T,>(path: string, apply: (data: T) => void, tracked = false) =>
      api
        .get<T>(path)
        .then(apply)
        .catch(() => undefined)
        .finally(() => {
          if (tracked) finish();
        });
    void load<{ conversations: Conversation[] }>('/conversations?limit=4', (d) => setRecent(d.conversations), true);
    void load<{ tasks: TaskRow[] }>('/tasks?limit=4', (d) => setTasks(d.tasks), true);
    void load<{ configured: IntegrationRow[] }>('/integrations', (d) => setIntegrations(d.configured), true);
    void load<{ executions: ActivityRow[] }>('/activity?limit=4', (d) => setActivity(d.executions), true);
    void load<{ automations: AutomationRow[] }>('/automations', (d) => setAutomations(d.automations));
    void load<{
      localTts?: { available: boolean };
      openaiKey?: boolean;
    }>('/voice/status', (d) =>
      setVoiceStatus({ localAvailable: d.localTts?.available, openaiConfigured: d.openaiKey }),
    );
  }, []);

  const { providers, settings } = boot;
  const ready = providers.length > 0;
  const activeTasks = tasks.filter((t) => ['running', 'planning', 'pending', 'verifying', 'awaiting_approval'].includes(t.status));
  const connected = integrations.filter((row) => row.connected);
  const scheduled = automations.filter((job) => job.enabled);

  const greeting = (() => {
    const hour = new Date().getHours();
    if (hour < 12) return 'Good morning.';
    if (hour < 18) return 'Good afternoon.';
    return 'Good evening.';
  })();

  const submitCommand = () => {
    const text = command.trim();
    if (!text) return;
    startChatWithPrompt(text, { autoSend: true, mode });
  };

  return (
    <div className="home-shell">
      <section className="home-center reveal">
        <div className="home-badge-pill">
          <span className={`dot ${ready ? '' : 'warn'}`} />
          <span>
            {ready
              ? `${providers.length} provider${providers.length === 1 ? '' : 's'} · ${boot.snapshot.tools} tools ready`
              : 'Connect a provider to unlock AI'}
          </span>
        </div>

        <KaalOrb size={76} phase={activeTasks.length > 0 ? 'thinking' : 'idle'} />

        <div className="home-hero-copy">
          <h1 className="home-greeting">
            {ready ? `${greeting} What should we do?` : 'Connect an AI provider to begin.'}
          </h1>
          <div className="home-status-line">
            <span>{connected.length} integration{connected.length === 1 ? '' : 's'}</span>
            <span className="dim">·</span>
            <span>
              {voiceStatus?.localAvailable || voiceStatus?.openaiConfigured
                ? 'Voice ready'
                : settings.voice.ttsProvider === 'openai-tts'
                  ? 'Voice needs key'
                  : 'Browser voice'}
            </span>
            {scheduled.length > 0 && (
              <>
                <span className="dim">·</span>
                <span>{scheduled.length} scheduled</span>
              </>
            )}
            {activeTasks.length > 0 && (
              <>
                <span className="dim">·</span>
                <span style={{ color: 'var(--cyan)' }}>{activeTasks.length} running</span>
              </>
            )}
          </div>
        </div>

        {/* Central Raycast × Perplexity Command Input */}
        <div className="home-command-box">
          <textarea
            ref={commandInputRef}
            className="home-command-input"
            value={command}
            onChange={(event) => setCommand(event.target.value)}
            placeholder="Ask a question, research the web, or delegate a multi-step task…"
            aria-label="Ask KAAL"
            onKeyDown={(event) => {
              if (event.key === 'Enter' && !event.shiftKey) {
                event.preventDefault();
                submitCommand();
              }
            }}
          />
          <div className="home-command-footer">
            <select
              className="select compact"
              value={mode}
              onChange={(event) => setMode(event.target.value as typeof mode)}
              aria-label="Execution mode"
            >
              <option value="ask">Ask</option>
              <option value="plan">Plan</option>
              <option value="execute">Execute</option>
              <option value="autonomous">Autonomous</option>
            </select>
            <button
              type="button"
              className="btn small ghost"
              onClick={() => navigate('live')}
              title="Open Live Talk voice assistant"
            >
              <Icon name="live" size={13} /> Voice
            </button>
            <button
              type="button"
              className="btn small ghost"
              onClick={() => navigate('agents')}
              title="Open Agent Control Center"
            >
              <Icon name="agents" size={13} /> Agents
            </button>
            <div className="spacer" />
            <span className="hint hide-sm" style={{ fontSize: 11, marginRight: 4 }}>
              <kbd className="kbd">↵</kbd> run
            </span>
            <button
              type="button"
              className="btn primary small"
              disabled={!command.trim()}
              onClick={submitCommand}
            >
              Run <Icon name="arrowUp" size={13} />
            </button>
          </div>
        </div>

        <div className="starter-grid">
          {PROMPTS.map((item) => (
            <button
              key={item.label}
              type="button"
              className="starter-card"
              onClick={() => {
                if (item.text.endsWith(' ')) {
                  setCommand(item.text);
                  setMode(item.mode);
                  window.setTimeout(() => commandInputRef.current?.focus(), 0);
                } else {
                  startChatWithPrompt(item.text, { autoSend: true, mode: item.mode });
                }
              }}
            >
              <span className="starter-icon" aria-hidden="true">
                <Icon name={item.icon} size={14} />
              </span>
              <span className="grow" style={{ minWidth: 0 }}>
                <span className="starter-title" style={{ display: 'block' }}>{item.label}</span>
                <span className="starter-desc" style={{ display: 'block' }}>{item.desc}</span>
              </span>
            </button>
          ))}
        </div>

        {approvals.length > 0 && (
          <div className="approval-card" style={{ maxWidth: 720 }}>
            <div className="row between" style={{ flexWrap: 'wrap', gap: 10 }}>
              <div className="stack" style={{ gap: 4 }}>
                <div className="row" style={{ gap: 8 }}>
                  <Icon name="alert" size={15} />
                  <span className="approval-card-title">
                    {approvals.length} action{approvals.length === 1 ? '' : 's'} waiting for approval
                  </span>
                </div>
                {approvals[0]!.actionHash && (
                  <span
                    className="approval-hash"
                    title={`Action hash: ${approvals[0]!.actionHash}`}
                  >
                    hash: {approvals[0]!.actionHash.slice(0, 12)}…
                  </span>
                )}
              </div>
              <div className="row" style={{ gap: 6 }}>
                <button
                  className="btn small"
                  onClick={() => void decideApproval(approvals[0]!.id, 'deny', approvals[0]!.actionHash)}
                >
                  Deny
                </button>
                <button
                  className="btn primary small"
                  onClick={() => void decideApproval(approvals[0]!.id, 'approve', approvals[0]!.actionHash)}
                >
                  Approve {approvals[0]!.tool}
                </button>
              </div>
            </div>
          </div>
        )}
      </section>

      <section className="home-quick-wrap" aria-label="Quick launch">
        <div className="quick-launch-grid">
          {QUICK_LAUNCH.map((item) => (
            <button
              key={item.key}
              type="button"
              className="quick-tile"
              onClick={() => navigate(item.key)}
            >
              <Icon name={item.icon} size={14} />
              <span className="truncate">{item.label}</span>
              <span className="spacer" />
              <Icon name="chevronRight" size={12} />
            </button>
          ))}
        </div>
      </section>

      {/* Clean hairline 3-column workspace summary (zero box soup) */}
      <section className="home-bento">
        <div className="bento-col">
          <div className="bento-head">
            <span>Active &amp; Recent Tasks</span>
            <button className="btn ghost small" style={{ height: 20, padding: '0 4px' }} onClick={() => navigate('tasks')}>
              All
            </button>
          </div>
          {loading ? (
            <SkeletonRows count={2} />
          ) : tasks.length === 0 ? (
            <div className="hint">No tasks yet. Run something in Execute mode to track steps here.</div>
          ) : (
            tasks.slice(0, 3).map((task) => (
              <button
                key={task.id}
                type="button"
                className="bento-item"
                onClick={() => navigate('tasks')}
              >
                <span
                  className={`dot ${
                    task.status === 'completed' ? '' : task.status === 'failed' ? 'off' : 'warn'
                  }`}
                />
                <div className="grow" style={{ minWidth: 0 }}>
                  <div className="list-title">{task.objective}</div>
                  <div className="list-meta">
                    {task.status.replace('_', ' ')} · {formatTime(task.updatedAt)}
                  </div>
                </div>
              </button>
            ))
          )}
        </div>

        <div className="bento-col">
          <div className="bento-head">
            <span>Recent Threads</span>
            <button className="btn ghost small" style={{ height: 20, padding: '0 4px' }} onClick={() => navigate('chat')}>
              Open
            </button>
          </div>
          {loading ? (
            <SkeletonRows count={2} />
          ) : recent.length === 0 ? (
            <div className="hint">Start a conversation above to see it here.</div>
          ) : (
            recent.slice(0, 3).map((conversation) => (
              <button
                key={conversation.id}
                type="button"
                className="bento-item"
                onClick={() => openConversation(conversation.id)}
              >
                <Icon name="chat" size={14} />
                <div className="grow" style={{ minWidth: 0 }}>
                  <div className="list-title">{conversation.title}</div>
                  <div className="list-meta">
                    {conversation.messageCount} messages · {formatTime(conversation.updatedAt)}
                  </div>
                </div>
              </button>
            ))
          )}
        </div>

        <div className="bento-col">
          <div className="bento-head">
            <span>Connected &amp; Activity</span>
            <button className="btn ghost small" style={{ height: 20, padding: '0 4px' }} onClick={() => navigate('integrations')}>
              Manage
            </button>
          </div>
          {loading ? (
            <SkeletonRows count={2} />
          ) : connected.length === 0 && activity.length === 0 ? (
            <div className="hint">Connect Google Workspace, GitHub, or databases from Integrations.</div>
          ) : (
            <>
              {connected.slice(0, 2).map((row) => (
                <button
                  key={row.id}
                  type="button"
                  className="bento-item"
                  onClick={() => navigate('integrations')}
                >
                  <span className="dot" />
                  <div className="grow" style={{ minWidth: 0 }}>
                    <div className="list-title">{row.name}</div>
                    <div className="list-meta">{row.actions.length} tools verified</div>
                  </div>
                  <Badge tone="green">live</Badge>
                </button>
              ))}
              {activity.slice(0, Math.max(1, 3 - connected.length)).map((row) => (
                <button
                  key={row.id}
                  type="button"
                  className="bento-item"
                  onClick={() => navigate('activity')}
                >
                  <Icon name="activity" size={13} />
                  <div className="grow" style={{ minWidth: 0 }}>
                    <div className="list-title">{row.summary}</div>
                    <div className="list-meta">{row.kind} · {formatTime(row.createdAt)}</div>
                  </div>
                </button>
              ))}
            </>
          )}
        </div>
      </section>
    </div>
  );
}
