import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ViewProps } from '../App';
import type { AutomationRow, Bootstrap, TaskRow } from '../types';
import { TasksView } from './Tasks';
import { AutomationsView } from './Automations';

function makeViewProps(overrides: Partial<ViewProps> = {}): ViewProps {
  const boot: Bootstrap = {
    snapshot: {
      version: '0.3.0',
      platform: 'linux',
      dataDir: '/tmp/kaal',
      conversations: 0,
      memories: 0,
      tools: 4,
      providers: 1,
      automations: 1,
      mcpServers: 0,
      integrations: 0,
      schedulerRunning: true,
      startupSupported: false,
      vault: 'local',
    },
    settings: {
      theme: 'dark',
      defaultModel: null,
      routingMode: 'automatic',
      agentMode: 'ask',
      autonomyLevel: 1,
      onboardingComplete: true,
      launchAtStartup: false,
      minimizeToTray: false,
      telemetryEnabled: false,
      syncEnabled: false,
      maxContextTokens: 8000,
      dailyBudgetUsd: 5,
      voice: {
        inputDevice: null,
        outputDevice: null,
        sttProvider: 'browser',
        ttsProvider: 'browser',
        ttsVoice: null,
        wakeWord: null,
        pushToTalk: true,
        handsFree: false,
        bargeIn: false,
        speechRate: 1,
        volume: 1,
        autoSpeak: false,
        localSttBinary: null,
        localSttModel: null,
      },
    },
    providers: [],
    models: [],
    toolCount: 4,
    capabilities: { platform: 'linux', computer: false, credentialManager: false },
  };
  return {
    boot,
    refresh: vi.fn(async () => undefined),
    notify: vi.fn(),
    navigate: vi.fn(),
    openConversation: vi.fn(),
    startChatWithPrompt: vi.fn(),
    openWizard: vi.fn(),
    themeConcept: 'obsidian',
    setThemeConcept: vi.fn(),
    themeMode: 'dark',
    setThemeMode: vi.fn(),
    approvals: [],
    decideApproval: vi.fn(async () => undefined),
    onEmergencyStop: vi.fn(async () => undefined),
    stopping: false,
    initialConversationId: null,
    initialChatPrompt: null,
    initialChatMode: null,
    initialAutoSend: false,
    clearChatIntent: vi.fn(),
    ...overrides,
  };
}

function jsonResponse(payload: unknown, status = 200) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status,
      headers: { 'Content-Type': 'application/json' },
    }),
  );
}

describe('TasksView filtering', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('groups planning/pending/verifying under Active and cancelled under Failed / Stopped', async () => {
    const now = new Date().toISOString();
    const tasks: TaskRow[] = [
      { id: 't1', objective: 'Pending research job', mode: 'execute', status: 'pending', createdAt: now, updatedAt: now, error: null },
      { id: 't1b', objective: 'Verifying draft job', mode: 'execute', status: 'verifying', createdAt: now, updatedAt: now, error: null },
      { id: 't2', objective: 'Cancelled migration job', mode: 'execute', status: 'cancelled', createdAt: now, updatedAt: now, error: null },
      { id: 't3', objective: 'Done summary job', mode: 'execute', status: 'completed', createdAt: now, updatedAt: now, error: null },
    ];
    vi.stubGlobal(
      'fetch',
      vi.fn((input: RequestInfo | URL) => {
        const url = String(input);
        if (url.includes('/api/tasks/')) return jsonResponse({ steps: [] });
        return jsonResponse({ tasks });
      }),
    );

    render(<TasksView {...makeViewProps()} />);
    expect((await screen.findAllByText('Pending research job')).length).toBeGreaterThan(0);

    const historyPanel = screen.getByText('Task history').closest('section')!;

    fireEvent.click(screen.getByRole('button', { name: /Active\s*2/ }));
    expect(within(historyPanel).getByText('Pending research job')).toBeInTheDocument();
    expect(within(historyPanel).getByText('Verifying draft job')).toBeInTheDocument();
    expect(within(historyPanel).queryByText('Cancelled migration job')).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Failed \/ Stopped\s*1/ }));
    expect(within(historyPanel).getByText('Cancelled migration job')).toBeInTheDocument();
    expect(within(historyPanel).queryByText('Pending research job')).not.toBeInTheDocument();
  });

  it('renders step.result and marks step.status === succeeded as completed', async () => {
    const now = new Date().toISOString();
    const tasks: TaskRow[] = [
      { id: 't1', objective: 'Check inbox', mode: 'execute', status: 'completed', createdAt: now, updatedAt: now, error: null },
    ];
    vi.stubGlobal(
      'fetch',
      vi.fn((input: RequestInfo | URL) => {
        const url = String(input);
        if (url.includes('/api/tasks/t1')) {
          return jsonResponse({
            steps: [
              {
                id: 's1',
                taskId: 't1',
                index: 0,
                title: 'Fetch messages',
                tool: 'gmail.list',
                status: 'succeeded',
                result: 'Fetched 3 unread emails',
                error: null,
                startedAt: now,
                finishedAt: now,
              },
            ],
          });
        }
        return jsonResponse({ tasks });
      }),
    );

    const { container } = render(<TasksView {...makeViewProps()} />);
    expect(await screen.findByText(/Fetched 3 unread emails/)).toBeInTheDocument();
    expect(container.querySelector('.tl-dot.ok')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Copy step 1 result' })).toBeInTheDocument();
  });
});

describe('AutomationsView controls & validation', () => {
  let calls: { url: string; method: string; body: unknown }[] = [];

  beforeEach(() => {
    calls = [];
    const job: AutomationRow = {
      id: 'auto-1',
      name: 'Morning briefing',
      description: 'Daily digest',
      trigger: { type: 'schedule', cron: '0 9 * * *' },
      steps: [
        {
          id: 'step-1',
          title: 'memory.search',
          tool: 'memory.search',
          arguments: {},
          condition: null,
          retries: 1,
          continueOnError: false,
        },
      ],
      enabled: true,
      lastRunAt: null,
      nextRunAt: new Date().toISOString(),
      lastStatus: null,
    };
    vi.stubGlobal(
      'fetch',
      vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        const method = init?.method ?? 'GET';
        calls.push({ url, method, body: init?.body ? JSON.parse(String(init.body)) : undefined });
        if (url.endsWith('/api/tools')) return jsonResponse({ tools: [{ name: 'memory.search', description: 'Search memory', category: 'memory', risk: 'low', requiresApproval: false, source: 'core' }] });
        if (method === 'PATCH' && url.includes('/api/automations/auto-1')) {
          return jsonResponse({ automation: { ...job, enabled: false } });
        }
        return jsonResponse({ automations: [job] });
      }),
    );
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('toggles an automation enabled state via PATCH', async () => {
    render(<AutomationsView {...makeViewProps()} />);
    expect(await screen.findByText('Morning briefing')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Active' }));
    await waitFor(() => {
      const patch = calls.find((c) => c.method === 'PATCH' && c.url.endsWith('/api/automations/auto-1'));
      expect(patch).toBeDefined();
      expect(patch?.body).toEqual({ enabled: false });
    });
  });

  it('validates step arguments JSON before enabling Create', async () => {
    render(<AutomationsView {...makeViewProps()} />);
    await screen.findByText('Morning briefing');
    fireEvent.click(screen.getByRole('button', { name: /New automation/i }));
    fireEvent.change(screen.getByPlaceholderText('Morning briefing'), { target: { value: 'Test job' } });
    const argsInput = screen.getByLabelText('Arguments (JSON)');
    fireEvent.change(argsInput, { target: { value: '{not-valid-json' } });
    expect(screen.getByRole('alert')).toHaveTextContent('Invalid JSON syntax.');
    expect(screen.getByRole('button', { name: 'Create' })).toBeDisabled();

    fireEvent.change(argsInput, { target: { value: '{"query":"hi"}' } });
    expect(screen.queryByText('Invalid JSON syntax.')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Create' })).toBeEnabled();
  });
});
