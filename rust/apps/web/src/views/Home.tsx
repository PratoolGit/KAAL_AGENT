import { useEffect, useState } from 'react';
import { api } from '../api';
import type { Conversation } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Panel, Stat, formatTime } from '../components/ui';
import { Icon } from '../icons';

export function HomeView({ boot, navigate, notify }: ViewProps) {
  const [recent, setRecent] = useState<Conversation[]>([]);
  const [sync, setSync] = useState<{ queued: number; enabled: boolean } | null>(null);

  useEffect(() => {
    void api
      .get<{ conversations: Conversation[] }>('/conversations?limit=6')
      .then((data) => setRecent(data.conversations))
      .catch(() => setRecent([]));
    void api
      .get<{ queued: number; enabled: boolean }>('/sync/status')
      .then(setSync)
      .catch(() => setSync(null));
  }, []);

  const { snapshot, providers, settings } = boot;
  const provider = providers[0];

  return (
    <div className="stack" style={{ gap: 18 }}>
      <div className="grid cols-4">
        <Stat
          value={snapshot.conversations}
          label="Conversations"
          hint="Persisted locally in SQLite"
        />
        <Stat value={snapshot.memories} label="Memories" hint="Searchable with FTS5" />
        <Stat value={snapshot.tools} label="Tools" hint="Agent-callable actions" />
        <Stat
          value={snapshot.automations}
          label="Automations"
          hint={snapshot.schedulerRunning ? 'Scheduler running' : 'Scheduler paused'}
        />
      </div>

      <div className="grid cols-2">
        <Panel
          title="Ask KAAL anything"
          subtitle="Chat with tools, memory and streaming answers"
          actions={
            <button className="btn primary small" onClick={() => navigate('chat')}>
              <Icon name="chat" size={14} /> Open chat
            </button>
          }
        >
          <div className="stack" style={{ gap: 12 }}>
            <div className="banner info">
              <Icon name="sparkles" size={16} />
              <span>
                {provider
                  ? `${provider.name} is connected with ${provider.models.length} models. ` +
                    `Default routing: ${settings.routingMode}.`
                  : 'No AI provider yet — add an API key in Settings → Providers to start.'}
              </span>
            </div>
            <div className="grid cols-2" style={{ gap: 10 }}>
              <button className="btn" onClick={() => navigate('live')}>
                <Icon name="live" size={15} /> Start Live Talk
              </button>
              <button className="btn" onClick={() => navigate('automations')}>
                <Icon name="automations" size={15} /> New automation
              </button>
              <button className="btn" onClick={() => navigate('memory')}>
                <Icon name="memory" size={15} /> Review memory
              </button>
              <button className="btn" onClick={() => navigate('agents')}>
                <Icon name="shield" size={15} /> Permissions
              </button>
            </div>
          </div>
        </Panel>

        <Panel
          title="System"
          subtitle="Everything runs on this machine"
          actions={<Badge tone="green">local-first</Badge>}
        >
          <dl className="kv">
            <dt>Version</dt>
            <dd>{snapshot.version}</dd>
            <dt>Platform</dt>
            <dd>{snapshot.platform}</dd>
            <dt>Vault</dt>
            <dd>{snapshot.vault}</dd>
            <dt>Data folder</dt>
            <dd className="mono">{snapshot.dataDir}</dd>
            <dt>Providers</dt>
            <dd>{snapshot.providers}</dd>
            <dt>MCP servers</dt>
            <dd>{snapshot.mcpServers}</dd>
            <dt>Sync</dt>
            <dd>
              {sync
                ? `${sync.enabled ? 'enabled' : 'disabled'} · ${sync.queued} queued`
                : 'unavailable'}
            </dd>
            <dt>Computer control</dt>
            <dd>{boot.capabilities.computer ? 'Windows UI Automation' : 'Windows only'}</dd>
          </dl>
        </Panel>
      </div>

      <Panel
        title="Recent conversations"
        subtitle="Pick up where you left off"
        actions={
          <button className="btn small" onClick={() => navigate('chat')}>
            View all
          </button>
        }
      >
        {recent.length === 0 ? (
          <Empty title="No conversations yet" icon="chat">
            Start a chat and it will appear here, stored locally and never uploaded unless you
            enable sync.
          </Empty>
        ) : (
          <div className="list">
            {recent.map((conversation) => (
              <button
                key={conversation.id}
                className="list-row"
                style={{ textAlign: 'left', cursor: 'pointer' }}
                onClick={() => navigate('chat')}
              >
                <Icon name="chat" size={16} />
                <div className="grow">
                  <div className="list-title">{conversation.title}</div>
                  <div className="list-meta">
                    {conversation.messageCount} messages · updated {formatTime(conversation.updatedAt)}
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
            Nothing is installed automatically — updates are signed and verified first.
          </span>
        </div>
      </Panel>
    </div>
  );
}
