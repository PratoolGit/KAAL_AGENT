import { useCallback, useEffect, useMemo, useState } from 'react';
import { api, ApiError, hasToken, setToken } from './api';
import type { Bootstrap, NavKey } from './types';
import { Icon } from './icons';
import { Badge, Spinner } from './components/ui';
import { Wizard } from './components/Wizard';
import { HomeView } from './views/Home';
import { ChatView } from './views/Chat';
import { LiveView } from './views/Live';
import { TasksView } from './views/Tasks';
import { AgentsView } from './views/Agents';
import { MemoryView } from './views/Memory';
import { IntegrationsView } from './views/Integrations';
import { McpView } from './views/Mcp';
import { AutomationsView } from './views/Automations';
import { ActivityView } from './views/Activity';
import { SettingsView } from './views/Settings';

export interface ViewProps {
  boot: Bootstrap;
  refresh: () => Promise<void>;
  notify: (message: string, tone?: 'success' | 'error') => void;
  navigate: (key: NavKey) => void;
}

const NAV: { key: NavKey; label: string; icon: string; title: string; sub: string }[] = [
  { key: 'home', label: 'Home', icon: 'home', title: 'Home', sub: 'Your assistant at a glance' },
  { key: 'chat', label: 'Chat', icon: 'chat', title: 'Chat', sub: 'Reasoning, tools and streaming answers' },
  { key: 'live', label: 'Live Talk', icon: 'live', title: 'Live Talk', sub: 'Hands-free voice conversation' },
  { key: 'tasks', label: 'Tasks', icon: 'tasks', title: 'Tasks', sub: 'Every agent run with its steps' },
  { key: 'agents', label: 'Agents', icon: 'agents', title: 'Agents', sub: 'Autonomy, tools and permissions' },
  { key: 'memory', label: 'Memory', icon: 'memory', title: 'Memory', sub: 'What KAAL remembers about you' },
  { key: 'integrations', label: 'Integrations', icon: 'integrations', title: 'Integrations', sub: 'Connect the services you already use' },
  { key: 'mcp', label: 'MCP', icon: 'mcp', title: 'MCP', sub: 'Model Context Protocol servers' },
  { key: 'automations', label: 'Automations', icon: 'automations', title: 'Automations', sub: 'Scheduled and event-driven work' },
  { key: 'activity', label: 'Activity', icon: 'activity', title: 'Activity', sub: 'Execution log and audit trail' },
  { key: 'settings', label: 'Settings', icon: 'settings', title: 'Settings', sub: 'Providers, voice, sync and updates' },
];

interface Toast {
  id: number;
  message: string;
  tone: 'success' | 'error' | 'info';
}

export default function App() {
  const [boot, setBoot] = useState<Bootstrap | null>(null);
  const [view, setView] = useState<NavKey>('home');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [tokenInput, setTokenInput] = useState('');
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [wizard, setWizard] = useState(false);

  const notify = useCallback((message: string, tone: 'success' | 'error' = 'success') => {
    const id = Date.now() + Math.random();
    setToasts((current) => [...current, { id, message, tone }]);
    window.setTimeout(() => {
      setToasts((current) => current.filter((toast) => toast.id !== id));
    }, 4200);
  }, []);

  const refresh = useCallback(async () => {
    const data = await api.get<Bootstrap>('/bootstrap');
    setBoot(data);
  }, []);

  useEffect(() => {
    let cancelled = false;
    async function load() {
      if (!hasToken()) {
        setLoading(false);
        return;
      }
      try {
        const data = await api.get<Bootstrap>('/bootstrap');
        if (cancelled) return;
        setBoot(data);
        setWizard(!data.settings.onboardingComplete);
        setError(null);
      } catch (cause) {
        if (cancelled) return;
        setError(cause instanceof ApiError ? cause.message : 'Unable to reach the KAAL core');
      } finally {
        if (!cancelled) setLoading(false);
      }
    }
    void load();
    return () => {
      cancelled = true;
    };
  }, []);

  const current = useMemo(() => NAV.find((item) => item.key === view) ?? NAV[0], [view]);

  if (!hasToken()) {
    return (
      <div className="overlay">
        <div className="modal">
          <div className="wizard-hero">
            <h1>Connect to KAAL</h1>
            <p>
              The desktop app opens this window with a one-time session token. Paste it below to
              continue in a browser.
            </p>
          </div>
          <div className="stack">
            <label className="field">
              <span>Session token</span>
              <input
                className="input"
                value={tokenInput}
                onChange={(event) => setTokenInput(event.target.value)}
                placeholder="Paste the token printed by kaal-api"
              />
            </label>
            <button
              className="btn primary"
              disabled={tokenInput.trim().length < 8}
              onClick={() => {
                setToken(tokenInput.trim());
                window.location.reload();
              }}
            >
              Connect
            </button>
          </div>
        </div>
      </div>
    );
  }

  if (loading) {
    return (
      <div className="overlay">
        <div className="row">
          <Spinner />
          <span className="muted">Starting KAAL…</span>
        </div>
      </div>
    );
  }

  if (!boot) {
    return (
      <div className="overlay">
        <div className="modal">
          <div className="wizard-hero">
            <h1>Core unavailable</h1>
            <p>{error ?? 'The local KAAL core did not respond.'}</p>
          </div>
          <div className="row end">
            <button className="btn" onClick={() => window.location.reload()}>
              Retry
            </button>
          </div>
        </div>
      </div>
    );
  }

  const activeModel =
    boot.settings.defaultModel ?? boot.models.find((model) => model.enabled)?.id ?? 'auto';
  const providerCount = boot.providers.length;

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark">K</div>
          <div className="brand-text">
            <div className="brand-title">KAAL</div>
            <div className="brand-sub">Personal OS</div>
          </div>
        </div>

        <nav className="nav" aria-label="Main navigation">
          {NAV.map((item) => (
            <button
              key={item.key}
              className={`nav-item ${view === item.key ? 'active' : ''}`}
              onClick={() => setView(item.key)}
              aria-current={view === item.key ? 'page' : undefined}
            >
              <Icon name={item.icon} />
              <span className="nav-label">{item.label}</span>
              {item.key === 'mcp' && boot.snapshot.mcpServers > 0 && (
                <span className="nav-badge">{boot.snapshot.mcpServers}</span>
              )}
              {item.key === 'automations' && boot.snapshot.automations > 0 && (
                <span className="nav-badge">{boot.snapshot.automations}</span>
              )}
            </button>
          ))}
        </nav>

        <div className="sidebar-footer">
          <div className="status-card">
            <div className="status-row">
              <span className={`dot ${providerCount ? '' : 'off'}`} />
              Providers
              <strong>{providerCount}</strong>
            </div>
            <div className="status-row">
              <span className="dot" />
              Tools
              <strong>{boot.snapshot.tools}</strong>
            </div>
            <div className="status-row">
              <span className={`dot ${boot.snapshot.schedulerRunning ? '' : 'warn'}`} />
              Automations
              <strong>{boot.snapshot.schedulerRunning ? 'live' : 'paused'}</strong>
            </div>
          </div>
          <div className="status-row small dim" style={{ padding: '0 6px' }}>
            v{boot.snapshot.version} · {boot.snapshot.platform}
          </div>
        </div>
      </aside>

      <main className="main">
        <header className="topbar">
          <div>
            <div className="page-title">{current.title}</div>
            <div className="page-sub">{current.sub}</div>
          </div>
          <div className="topbar-actions">
            <Badge tone="violet">{activeModel}</Badge>
            <Badge tone={providerCount ? 'green' : 'amber'}>
              {providerCount ? 'AI ready' : 'no provider'}
            </Badge>
            <Badge tone="cyan">autonomy {boot.settings.autonomyLevel}/3</Badge>
            <button className="btn small" onClick={() => void refresh()}>
              <Icon name="refresh" size={14} /> Refresh
            </button>
          </div>
        </header>

        <div className={`content ${view === 'chat' || view === 'live' ? 'flush' : ''}`}>
          {view === 'home' && (
            <HomeView boot={boot} refresh={refresh} notify={notify} navigate={setView} />
          )}
          {view === 'chat' && (
            <ChatView boot={boot} refresh={refresh} notify={notify} navigate={setView} />
          )}
          {view === 'live' && (
            <LiveView boot={boot} refresh={refresh} notify={notify} navigate={setView} />
          )}
          {view === 'tasks' && (
            <TasksView boot={boot} refresh={refresh} notify={notify} navigate={setView} />
          )}
          {view === 'agents' && (
            <AgentsView boot={boot} refresh={refresh} notify={notify} navigate={setView} />
          )}
          {view === 'memory' && (
            <MemoryView boot={boot} refresh={refresh} notify={notify} navigate={setView} />
          )}
          {view === 'integrations' && (
            <IntegrationsView boot={boot} refresh={refresh} notify={notify} navigate={setView} />
          )}
          {view === 'mcp' && (
            <McpView boot={boot} refresh={refresh} notify={notify} navigate={setView} />
          )}
          {view === 'automations' && (
            <AutomationsView boot={boot} refresh={refresh} notify={notify} navigate={setView} />
          )}
          {view === 'activity' && (
            <ActivityView boot={boot} refresh={refresh} notify={notify} navigate={setView} />
          )}
          {view === 'settings' && (
            <SettingsView boot={boot} refresh={refresh} notify={notify} navigate={setView} />
          )}
        </div>
      </main>

      {wizard && (
        <Wizard
          boot={boot}
          onClose={() => setWizard(false)}
          onDone={async () => {
            setWizard(false);
            await refresh();
            notify('KAAL is ready');
          }}
          notify={notify}
        />
      )}

      <div className="toasts">
        {toasts.map((toast) => (
          <div key={toast.id} className={`toast ${toast.tone}`}>
            {toast.message}
          </div>
        ))}
      </div>
    </div>
  );
}
