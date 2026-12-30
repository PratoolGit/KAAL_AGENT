import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, hasToken } from './api';
import type { ActivityRow, ApprovalRow, Bootstrap, EmergencyStopResponse, NavKey, TaskRow } from './types';
import { Icon } from './icons';
import { Badge, ErrorBoundary, Spinner, formatTime, riskTone, useFocusTrap } from './components/ui';
import { Wizard } from './components/Wizard';
import { CommandPalette, type CommandItem } from './components/CommandPalette';
import { CompanionOverlay } from './components/CompanionOverlay';
import {
  THEME_CONCEPTS,
  applyTheme,
  loadThemeConcept,
  loadThemeMode,
  type ThemeConcept,
  type ThemeMode,
} from './theme';
import { HomeView } from './views/Home';
import { ChatView } from './views/Chat';
import { LiveView } from './views/Live';
import { TasksView } from './views/Tasks';
import { AgentsView } from './views/Agents';
import { ComputerView } from './views/Computer';
import { BrowserView } from './views/Browser';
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
  openConversation: (conversationId: string) => void;
  startChatWithPrompt: (prompt: string, options?: { autoSend?: boolean; mode?: 'ask' | 'plan' | 'execute' | 'autonomous' }) => void;
  openWizard: () => void;
  themeConcept: ThemeConcept;
  setThemeConcept: (concept: ThemeConcept) => void;
  themeMode: ThemeMode;
  setThemeMode: (mode: ThemeMode) => void;
  approvals: ApprovalRow[];
  decideApproval: (id: string, decision: 'approve' | 'deny', actionHash?: string) => Promise<void>;
  onEmergencyStop: () => Promise<void>;
  stopping: boolean;
  initialConversationId: string | null;
  initialChatPrompt: string | null;
  initialChatMode: 'ask' | 'plan' | 'execute' | 'autonomous' | null;
  initialAutoSend: boolean;
  clearChatIntent: () => void;
}

interface NavEntry {
  key: NavKey;
  label: string;
  icon: string;
  title: string;
  sub: string;
  group: 'Core' | 'Workspace' | 'System';
}

const NAV: NavEntry[] = [
  { key: 'home', label: 'Home', icon: 'home', title: 'Home', sub: 'Your assistant at a glance', group: 'Core' },
  { key: 'chat', label: 'Chat', icon: 'chat', title: 'Chat', sub: 'Reasoning, tools and streaming answers', group: 'Core' },
  { key: 'live', label: 'Live Talk', icon: 'live', title: 'Live Talk', sub: 'Hands-free voice conversation', group: 'Core' },
  { key: 'tasks', label: 'Tasks', icon: 'tasks', title: 'Tasks', sub: 'Every agent run with its steps and approvals', group: 'Workspace' },
  { key: 'agents', label: 'Agents', icon: 'agents', title: 'Agents', sub: 'Autonomy, specialized roles and permissions', group: 'Workspace' },
  { key: 'computer', label: 'Computer Use', icon: 'terminal', title: 'Computer Use', sub: 'Desktop automation status, windows and screenshots', group: 'Workspace' },
  { key: 'browser', label: 'Browser', icon: 'globe', title: 'Browser', sub: 'Managed browser profile and fenced page snapshots', group: 'Workspace' },
  { key: 'memory', label: 'Memory', icon: 'memory', title: 'Memory', sub: 'What KAAL remembers about you', group: 'Workspace' },
  { key: 'integrations', label: 'Integrations', icon: 'integrations', title: 'Integrations', sub: 'Connect the services you already use', group: 'Workspace' },
  { key: 'mcp', label: 'MCP', icon: 'mcp', title: 'MCP', sub: 'Model Context Protocol servers', group: 'Workspace' },
  { key: 'automations', label: 'Automations', icon: 'automations', title: 'Automations', sub: 'Scheduled and event-driven work', group: 'Workspace' },
  { key: 'activity', label: 'Activity Center', icon: 'activity', title: 'Activity Center', sub: 'Agent actions, task outcomes and security history', group: 'System' },
  { key: 'settings', label: 'Settings', icon: 'settings', title: 'Settings', sub: 'Appearance, providers, voice, sync and updates', group: 'System' },
];

const NAV_GROUPS: ('Core' | 'Workspace' | 'System')[] = ['Core', 'Workspace', 'System'];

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
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [wizard, setWizard] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [mobileNavOpen, setMobileNavOpen] = useState(false);
  const [approvals, setApprovals] = useState<ApprovalRow[]>([]);
  const [recentActivity, setRecentActivity] = useState<ActivityRow[]>([]);
  const [companionTasks, setCompanionTasks] = useState<TaskRow[]>([]);
  const [companionOpen, setCompanionOpen] = useState<boolean>(() => {
    try {
      return localStorage.getItem('kaal.companion.open') === '1';
    } catch {
      return false;
    }
  });
  const [stopping, setStopping] = useState(false);
  const [initialConversationId, setInitialConversationId] = useState<string | null>(null);
  const [initialChatPrompt, setInitialChatPrompt] = useState<string | null>(null);
  const [initialChatMode, setInitialChatMode] = useState<'ask' | 'plan' | 'execute' | 'autonomous' | null>(null);
  const [initialAutoSend, setInitialAutoSend] = useState(false);
  const [sidebarCollapsed, setSidebarCollapsed] = useState<boolean>(() => {
    try {
      return localStorage.getItem('kaal.sidebar.collapsed') === '1';
    } catch {
      return false;
    }
  });
  const [themeConcept, setThemeConceptState] = useState<ThemeConcept>(loadThemeConcept);
  const [themeMode, setThemeModeState] = useState<ThemeMode>(loadThemeMode);
  const autoOpenedWizard = useRef(false);
  const drawerRef = useRef<HTMLElement | null>(null);
  useFocusTrap(drawerOpen, drawerRef);

  useEffect(() => {
    const entry = NAV.find((item) => item.key === view);
    document.title = entry ? `${entry.title} — KAAL` : 'KAAL — Personal AI Workstation';
  }, [view]);

  const toggleSidebar = useCallback(() => {
    setSidebarCollapsed((cur) => {
      const next = !cur;
      try {
        localStorage.setItem('kaal.sidebar.collapsed', next ? '1' : '0');
      } catch {
        /* ignore */
      }
      return next;
    });
  }, []);

  const toggleCompanion = useCallback(() => {
    setCompanionOpen((cur) => {
      const next = !cur;
      try {
        localStorage.setItem('kaal.companion.open', next ? '1' : '0');
      } catch {
        /* ignore */
      }
      return next;
    });
  }, []);

  const setThemeConcept = useCallback(
    (concept: ThemeConcept) => {
      setThemeConceptState(concept);
      applyTheme(concept, themeMode);
    },
    [themeMode],
  );

  const setThemeMode = useCallback(
    (mode: ThemeMode) => {
      setThemeModeState(mode);
      applyTheme(themeConcept, mode);
    },
    [themeConcept],
  );

  useEffect(() => {
    applyTheme(themeConcept, themeMode);
  }, [themeConcept, themeMode]);

  const notify = useCallback((message: string, tone: 'success' | 'error' = 'success') => {
    const id = Date.now() + Math.random();
    setToasts((current) => [...current, { id, message, tone }]);
    window.setTimeout(() => {
      setToasts((current) => current.filter((toast) => toast.id !== id));
    }, 4200);
  }, []);

  const refreshApprovals = useCallback(async () => {
    if (!hasToken()) return;
    try {
      const data = await api.get<{ approvals: ApprovalRow[] }>('/approvals');
      setApprovals(data.approvals);
    } catch {
      /* ignore background poll failure */
    }
  }, []);

  const refresh = useCallback(async () => {
    const data = await api.get<Bootstrap>('/bootstrap');
    setBoot(data);
    void refreshApprovals();
  }, [refreshApprovals]);

  const decideApproval = useCallback(
    async (id: string, decision: 'approve' | 'deny', actionHash?: string) => {
      try {
        const body = actionHash ? { decision, actionHash } : { decision };
        await api.post(`/approvals/${id}`, body);
        notify(decision === 'approve' ? 'Action approved' : 'Action denied');
        await refreshApprovals();
      } catch (failure) {
        notify((failure as Error).message, 'error');
      }
    },
    [notify, refreshApprovals],
  );

  const triggerEmergencyStop = useCallback(async () => {
    if (stopping) return;
    setStopping(true);
    try {
      const result = await api.post<EmergencyStopResponse>('/stop');
      notify(
        `Stopped ${result.cancelledRuns} active run(s), ${result.stoppedMcpServers} MCP server(s)`,
      );
      window.dispatchEvent(new CustomEvent('kaal:emergency-stop'));
      await Promise.allSettled([refresh(), refreshApprovals()]);
      if (drawerOpen) {
        void api
          .get<{ executions: ActivityRow[] }>('/activity?limit=12')
          .then((data) => setRecentActivity(data.executions))
          .catch(() => undefined);
      }
    } catch (failure) {
      notify(`Emergency Stop failed: ${(failure as Error).message}`, 'error');
    } finally {
      setStopping(false);
    }
  }, [drawerOpen, notify, refresh, refreshApprovals, stopping]);

  useEffect(() => {
    let cancelled = false;
    if (!hasToken()) {
      setLoading(false);
      return;
    }
    void api
      .get<Bootstrap>('/bootstrap')
      .then((data) => {
        if (cancelled) return;
        setBoot(data);
        setError(null);
        if (!data.settings.onboardingComplete && !autoOpenedWizard.current) {
          autoOpenedWizard.current = true;
          setWizard(true);
        }
        void refreshApprovals();
      })
      .catch((failure: Error) => {
        if (!cancelled) setError(failure.message);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [refreshApprovals]);

  // Lightweight approval polling while the app is open.
  useEffect(() => {
    if (!boot) return;
    const timer = window.setInterval(() => void refreshApprovals(), 15000);
    return () => window.clearInterval(timer);
  }, [boot, refreshApprovals]);

  // Fetch recent activity when the notifications drawer opens.
  useEffect(() => {
    if (!drawerOpen || !boot) return;
    void api
      .get<{ executions: ActivityRow[] }>('/activity?limit=12')
      .then((data) => setRecentActivity(data.executions))
      .catch(() => setRecentActivity([]));
    void refreshApprovals();
  }, [drawerOpen, boot, refreshApprovals]);

  // Poll tasks while the floating Companion overlay is open.
  useEffect(() => {
    if (!companionOpen || !boot) return;
    const load = () => {
      void api
        .get<{ tasks: TaskRow[] }>('/tasks')
        .then((data) => setCompanionTasks(data.tasks ?? []))
        .catch(() => undefined);
    };
    load();
    const timer = window.setInterval(load, 8000);
    return () => window.clearInterval(timer);
  }, [companionOpen, boot]);

  // Global shortcuts: Ctrl/Cmd+Shift+Escape for emergency stop, Ctrl/Cmd+K for command palette, Ctrl/Cmd+B for sidebar, Ctrl/Cmd+N for new chat.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.shiftKey && event.key === 'Escape') {
        event.preventDefault();
        void triggerEmergencyStop();
      } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        setPaletteOpen((open) => !open);
      } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'b') {
        event.preventDefault();
        toggleSidebar();
      } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'n') {
        event.preventDefault();
        setInitialChatPrompt('');
        setInitialConversationId(null);
        setInitialChatMode(null);
        setInitialAutoSend(false);
        setView('chat');
        setMobileNavOpen(false);
      } else if (event.key === 'Escape' && drawerOpen) {
        setDrawerOpen(false);
      } else if (event.key === 'Escape' && mobileNavOpen) {
        setMobileNavOpen(false);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [drawerOpen, mobileNavOpen, toggleSidebar, triggerEmergencyStop]);

  const openWizard = useCallback(() => setWizard(true), []);

  const navigate = useCallback((key: NavKey) => {
    setView(key);
    setMobileNavOpen(false);
  }, []);

  const openConversation = useCallback((conversationId: string) => {
    setInitialConversationId(conversationId);
    setInitialChatPrompt(null);
    setInitialChatMode(null);
    setInitialAutoSend(false);
    setView('chat');
    setMobileNavOpen(false);
  }, []);

  const startChatWithPrompt = useCallback(
    (
      prompt: string,
      options?: { autoSend?: boolean; mode?: 'ask' | 'plan' | 'execute' | 'autonomous' },
    ) => {
      setInitialChatPrompt(prompt);
      setInitialConversationId(null);
      setInitialChatMode(options?.mode ?? null);
      setInitialAutoSend(Boolean(options?.autoSend));
      setView('chat');
      setMobileNavOpen(false);
    },
    [],
  );

  const clearChatIntent = useCallback(() => {
    setInitialConversationId(null);
    setInitialChatPrompt(null);
    setInitialChatMode(null);
    setInitialAutoSend(false);
  }, []);

  const commandItems = useMemo<CommandItem[]>(() => {
    const navCmds: CommandItem[] = NAV.map((item) => ({
      id: `nav-${item.key}`,
      label: item.label,
      group: item.group,
      hint: item.sub,
      icon: item.icon,
      run: () => navigate(item.key),
    }));
    const actions: CommandItem[] = [
      {
        id: 'action-emergency-stop',
        label: 'Emergency Stop',
        group: 'Actions',
        hint: 'Cancel active runs and stop MCP servers (Ctrl+Shift+Esc)',
        icon: 'stop',
        danger: true,
        run: () => void triggerEmergencyStop(),
      },
      {
        id: 'action-new-chat',
        label: 'New chat',
        group: 'Actions',
        hint: 'Start a fresh conversation with KAAL',
        icon: 'plus',
        run: () => startChatWithPrompt(''),
      },
      {
        id: 'action-wizard',
        label: 'Run setup wizard',
        group: 'Actions',
        hint: 'Configure provider, voice and autonomy',
        icon: 'sparkles',
        run: () => setWizard(true),
      },
      {
        id: 'action-approvals',
        label: 'Open notifications & approvals',
        group: 'Actions',
        hint: `${approvals.length} pending`,
        icon: 'bell',
        run: () => setDrawerOpen(true),
      },
      {
        id: 'action-companion',
        label: companionOpen ? 'Hide KAAL Companion' : 'Show KAAL Companion',
        group: 'Actions',
        hint: 'Toggle floating agent control overlay',
        icon: 'sparkles',
        run: () => toggleCompanion(),
      },
      {
        id: 'action-mode-toggle',
        label: `Switch to ${themeMode === 'dark' ? 'Light' : 'Dark'} mode`,
        group: 'Appearance',
        icon: themeMode === 'dark' ? 'sun' : 'moon',
        run: () => setThemeMode(themeMode === 'dark' ? 'light' : 'dark'),
      },
      ...THEME_CONCEPTS.map((c) => ({
        id: `theme-${c.id}`,
        label: `Theme: ${c.name}`,
        group: 'Appearance',
        hint: c.desc,
        icon: 'sparkles',
        run: () => setThemeConcept(c.id),
      })),
    ];
    return [...actions, ...navCmds];
  }, [approvals.length, companionOpen, navigate, setThemeConcept, setThemeMode, startChatWithPrompt, themeMode, toggleCompanion, triggerEmergencyStop]);

  const viewProps = useMemo<ViewProps | null>(() => {
    if (!boot) return null;
    return {
      boot,
      refresh,
      notify,
      navigate,
      openConversation,
      startChatWithPrompt,
      openWizard,
      themeConcept,
      setThemeConcept,
      themeMode,
      setThemeMode,
      approvals,
      decideApproval,
      onEmergencyStop: triggerEmergencyStop,
      stopping,
      initialConversationId,
      initialChatPrompt,
      initialChatMode,
      initialAutoSend,
      clearChatIntent,
    };
  }, [
    approvals,
    boot,
    clearChatIntent,
    decideApproval,
    initialAutoSend,
    initialChatMode,
    initialChatPrompt,
    initialConversationId,
    navigate,
    notify,
    openConversation,
    openWizard,
    refresh,
    setThemeConcept,
    setThemeMode,
    startChatWithPrompt,
    stopping,
    themeConcept,
    themeMode,
    triggerEmergencyStop,
  ]);

  if (!hasToken()) {
    return (
      <div className="overlay">
        <div className="modal">
          <div className="wizard-hero">
            <h1>Open KAAL Desktop</h1>
            <p>
              KAAL runs as a native Windows application. Launch it from the Start menu or desktop
              shortcut to access your assistant, tools and settings.
            </p>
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

  if (!boot || !viewProps) {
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

  const current = NAV.find((item) => item.key === view) ?? NAV[0]!;
  const activeModel =
    boot.settings.defaultModel ?? boot.models.find((model) => model.enabled)?.id ?? 'auto';
  const providerCount = boot.providers.length;

  return (
    <div className={`app ${sidebarCollapsed ? 'sidebar-collapsed' : ''}`}>
      <a href="#main-content" className="visually-hidden skip-link">
        Skip to main content
      </a>
      {mobileNavOpen && (
        <div className="sidebar-backdrop" onClick={() => setMobileNavOpen(false)} role="presentation" />
      )}
      <aside className={`sidebar ${mobileNavOpen ? 'open' : ''}`}>
        <div className="brand">
          <img src="/kaal-icon.png" alt="KAAL" className="brand-logo" />
          <div className="brand-text">
            <div className="brand-title">KAAL</div>
          </div>
          {!sidebarCollapsed && (
            <button
              className="icon-btn sidebar-toggle"
              onClick={toggleSidebar}
              aria-label="Collapse sidebar"
              title="Collapse sidebar (Ctrl+B)"
            >
              <Icon name="panelLeft" size={14} />
            </button>
          )}
        </div>

        <button
          type="button"
          className="sidebar-new-chat"
          onClick={() => startChatWithPrompt('')}
          title="New chat (Ctrl+N)"
          aria-label="New chat"
        >
          <Icon name="plus" size={14} />
          <span className="sidebar-new-chat-label">New chat</span>
          <kbd className="kbd">Ctrl N</kbd>
        </button>

        <nav className="nav" aria-label="Main navigation">
          {NAV_GROUPS.map((group) => (
            <div className="nav-section" key={group}>
              <div className="nav-section-label">{group}</div>
              {NAV.filter((item) => item.group === group).map((item) => (
                <button
                  key={item.key}
                  className={`nav-item ${view === item.key ? 'active' : ''}`}
                  onClick={() => navigate(item.key)}
                  aria-current={view === item.key ? 'page' : undefined}
                  title={sidebarCollapsed ? item.label : undefined}
                >
                  <Icon name={item.icon} size={15} />
                  <span className="nav-label">{item.label}</span>
                  {item.key === 'tasks' && approvals.length > 0 && (
                    <span className="nav-badge warn">{approvals.length}</span>
                  )}
                  {item.key === 'mcp' && boot.snapshot.mcpServers > 0 && (
                    <span className="nav-badge">{boot.snapshot.mcpServers}</span>
                  )}
                  {item.key === 'automations' && boot.snapshot.automations > 0 && (
                    <span className="nav-badge">{boot.snapshot.automations}</span>
                  )}
                </button>
              ))}
            </div>
          ))}
        </nav>

        <div className="sidebar-footer">
          <button
            type="button"
            className="core-capsule"
            onClick={() => navigate('settings')}
            title="View providers, routing & system settings"
          >
            <div className="core-capsule-head">
              <span className={`dot ${providerCount ? '' : 'warn'}`} />
              <span>{providerCount ? 'Core ready' : 'Setup needed'}</span>
              <span className="spacer" />
              <span className="dim" style={{ fontSize: 10 }}>
                v{boot.snapshot.version}
              </span>
            </div>
            <div className="core-capsule-meta">
              <div className="core-metric">
                <strong>{providerCount}</strong>
                <span>Providers</span>
              </div>
              <div className="core-metric">
                <strong>{boot.snapshot.tools}</strong>
                <span>Tools</span>
              </div>
              <div className="core-metric">
                <strong>{boot.snapshot.schedulerRunning ? 'Live' : 'Paused'}</strong>
                <span>Scheduler</span>
              </div>
            </div>
          </button>
          <div className="row between small dim" style={{ padding: '0 4px', fontSize: 10.5 }}>
            <span>{boot.snapshot.platform}</span>
            <span>Local-first</span>
          </div>
        </div>
      </aside>

      <main id="main-content" tabIndex={-1} className="main">
        <header className="topbar">
          <div className="topbar-crumb">
            <button
              className="icon-btn mobile-menu-btn"
              aria-label="Open navigation"
              onClick={() => setMobileNavOpen(true)}
            >
              <Icon name="menu" size={16} />
            </button>
            {sidebarCollapsed && (
              <button
                className="icon-btn"
                aria-label="Expand sidebar"
                title="Expand sidebar (Ctrl+B)"
                onClick={toggleSidebar}
              >
                <Icon name="panelLeft" size={15} />
              </button>
            )}
            <span className="topbar-icon" aria-hidden="true">
              <Icon name={current.icon} size={13} />
            </span>
            <span className="page-title">{current.title}</span>
            <span className="dim" aria-hidden="true">·</span>
            <span className="page-sub">{current.sub}</span>
          </div>
          <div className="topbar-actions">
            <button
              type="button"
              className="btn small danger emergency-stop-btn"
              onClick={() => void triggerEmergencyStop()}
              disabled={stopping}
              aria-label="Emergency Stop"
              title="Emergency Stop — cancel active runs and stop MCP servers (Ctrl+Shift+Esc)"
            >
              <Icon name="stop" size={12} />
              <span>{stopping ? 'Stopping…' : 'Stop'}</span>
            </button>
            <button
              className="cmdk-trigger"
              onClick={() => setPaletteOpen(true)}
              aria-label="Open command palette"
            >
              <Icon name="search" size={13} />
              <span className="cmdk-label-text">Search or jump…</span>
              <kbd className="kbd">Ctrl K</kbd>
            </button>
            <button
              className={`icon-btn ${companionOpen ? 'active' : ''}`}
              onClick={toggleCompanion}
              aria-pressed={companionOpen}
              aria-label="Toggle KAAL Companion"
              title={companionOpen ? 'Hide KAAL Companion' : 'Show KAAL Companion'}
            >
              <Icon name="sparkles" size={15} />
            </button>
            <button
              className="icon-btn topbar-bell"
              onClick={() => setDrawerOpen(true)}
              aria-label="Notifications and approvals"
              title="Notifications and approvals"
            >
              <Icon name="bell" size={15} />
              {approvals.length > 0 && <span className="bell-count">{approvals.length}</span>}
            </button>
            <button
              className="icon-btn"
              onClick={() => setThemeMode(themeMode === 'dark' ? 'light' : 'dark')}
              aria-label={`Switch to ${themeMode === 'dark' ? 'light' : 'dark'} mode`}
              title={`Switch to ${themeMode === 'dark' ? 'light' : 'dark'} mode`}
            >
              <Icon name={themeMode === 'dark' ? 'sun' : 'moon'} size={15} />
            </button>
            <button
              className="icon-btn"
              onClick={() => void refresh()}
              aria-label="Refresh"
              title="Refresh data"
            >
              <Icon name="refresh" size={14} />
            </button>
            {providerCount === 0 ? (
              <button className="btn small primary" onClick={() => setWizard(true)}>
                Setup
              </button>
            ) : (
              <span className="status-indicator" title={`Active model: ${activeModel}`}>
                <span className="dot" />
                <span className="truncate" style={{ maxWidth: 120 }}>
                  {activeModel}
                </span>
              </span>
            )}
          </div>
        </header>

        <div
          key={view}
          className={`content page-enter ${view === 'chat' || view === 'live' ? 'flush' : ''}`}
        >
          <ErrorBoundary>
            {view === 'home' && <HomeView {...viewProps} />}
            {view === 'chat' && <ChatView {...viewProps} />}
            {view === 'live' && <LiveView {...viewProps} />}
            {view === 'tasks' && <TasksView {...viewProps} />}
            {view === 'agents' && <AgentsView {...viewProps} />}
            {view === 'computer' && <ComputerView {...viewProps} />}
            {view === 'browser' && <BrowserView {...viewProps} />}
            {view === 'memory' && <MemoryView {...viewProps} />}
            {view === 'integrations' && <IntegrationsView {...viewProps} />}
            {view === 'mcp' && <McpView {...viewProps} />}
            {view === 'automations' && <AutomationsView {...viewProps} />}
            {view === 'activity' && <ActivityView {...viewProps} />}
            {view === 'settings' && <SettingsView {...viewProps} />}
          </ErrorBoundary>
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

      <CommandPalette
        open={paletteOpen}
        items={commandItems}
        onClose={() => setPaletteOpen(false)}
      />

      {companionOpen && (
        <CompanionOverlay
          approvals={approvals}
          tasks={companionTasks}
          stopping={stopping}
          onEmergencyStop={triggerEmergencyStop}
          onClose={toggleCompanion}
          notify={notify}
        />
      )}

      {drawerOpen && (
        <div className="drawer-overlay" onClick={() => setDrawerOpen(false)} role="presentation">
          <aside
            ref={drawerRef}
            tabIndex={-1}
            className="drawer"
            onClick={(event) => event.stopPropagation()}
            role="dialog"
            aria-modal="true"
            aria-label="Notifications and approvals"
          >
            <div className="drawer-head">
              <Icon name="bell" size={16} />
              <div className="grow">
                <div className="panel-title">Inbox &amp; Approvals</div>
                <div className="panel-sub">{approvals.length} awaiting your decision</div>
              </div>
              <button
                type="button"
                className="icon-btn"
                data-autofocus
                onClick={() => setDrawerOpen(false)}
                aria-label="Close notifications"
              >
                <Icon name="x" size={15} />
              </button>
            </div>
            <div className="drawer-body">
              <div className="stack" style={{ gap: 8 }}>
                <div className="nav-section-label" style={{ padding: 0 }}>
                  Pending approvals
                </div>
                {approvals.length === 0 ? (
                  <div className="hint">No actions are waiting for approval.</div>
                ) : (
                  approvals.map((item) => (
                    <div key={item.id} className="approval-card">
                      <div className="row between" style={{ gap: 8 }}>
                        <span className="approval-card-title">{item.tool}</span>
                        <Badge tone={riskTone(item.risk)}>{item.risk}</Badge>
                      </div>
                      <div className="small muted">{item.summary}</div>
                      {item.actionHash && (
                        <span className="approval-hash" title={`Action hash: ${item.actionHash}`}>
                          hash: {item.actionHash.slice(0, 12)}…
                        </span>
                      )}
                      <pre className="approval-card-args mono">
                        {JSON.stringify(item.arguments, null, 2)}
                      </pre>
                      <div className="row end" style={{ gap: 6 }}>
                        <button
                          type="button"
                          className="btn small"
                          onClick={() => void decideApproval(item.id, 'deny', item.actionHash)}
                        >
                          Deny
                        </button>
                        <button
                          type="button"
                          className="btn primary small"
                          onClick={() => void decideApproval(item.id, 'approve', item.actionHash)}
                        >
                          Approve
                        </button>
                      </div>
                    </div>
                  ))
                )}
              </div>
              <div className="divider" />
              <div className="stack" style={{ gap: 8 }}>
                <div className="nav-section-label" style={{ padding: 0 }}>
                  Recent activity
                </div>
                {recentActivity.length === 0 ? (
                  <div className="hint">No recent tool executions.</div>
                ) : (
                  recentActivity.map((row) => (
                    <div key={row.id} className="list-row">
                      <div className="grow">
                        <div className="list-title">{row.summary}</div>
                        <div className="list-meta">
                          {row.kind} · {formatTime(row.createdAt)}
                        </div>
                      </div>
                      <Badge tone={row.success ? 'green' : 'red'}>
                        {row.success ? 'ok' : 'fail'}
                      </Badge>
                    </div>
                  ))
                )}
              </div>
            </div>
            <div className="drawer-foot">
              <button
                type="button"
                className="btn small ghost"
                onClick={() => {
                  setDrawerOpen(false);
                  navigate('tasks');
                }}
              >
                <Icon name="tasks" size={13} /> Open Tasks
              </button>
              <button
                type="button"
                className="btn small ghost"
                onClick={() => {
                  setDrawerOpen(false);
                  navigate('activity');
                }}
              >
                <Icon name="activity" size={13} /> Full Activity
              </button>
            </div>
          </aside>
        </div>
      )}

      <div className="toasts" aria-live="polite">
        {toasts.map((toast) => (
          <div key={toast.id} className={`toast ${toast.tone}`} role={toast.tone === 'error' ? 'alert' : 'status'}>
            <span className="toast-icon" aria-hidden="true">
              <Icon
                name={toast.tone === 'error' ? 'alert' : toast.tone === 'success' ? 'check' : 'info'}
                size={13}
              />
            </span>
            <span className="grow">{toast.message}</span>
            <button
              type="button"
              className="toast-close"
              aria-label="Dismiss notification"
              onClick={() => setToasts((current) => current.filter((t) => t.id !== toast.id))}
            >
              <Icon name="x" size={12} />
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}
