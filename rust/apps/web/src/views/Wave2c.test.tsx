import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ViewProps } from '../App';
import type { Bootstrap } from '../types';
import { SettingsView } from './Settings';
import { ActivityView } from './Activity';
import { ComputerView } from './Computer';
import { AgentsView } from './Agents';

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
      automations: 0,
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

describe('SettingsView routingMode contract', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('sends economy and quality and never offers cheapest/fastest/best', async () => {
    const calls: { url: string; method: string; body: unknown }[] = [];
    vi.stubGlobal(
      'fetch',
      vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        const method = init?.method ?? 'GET';
        calls.push({ url, method, body: init?.body ? JSON.parse(String(init.body)) : undefined });
        if (url.includes('/api/providers/catalog') || url.includes('/api/provider')) return jsonResponse({ kinds: [] });
        if (url.includes('/api/settings') && method === 'PATCH') return jsonResponse({ updated: true });
        return jsonResponse({ kinds: [] });
      }),
    );

    render(<SettingsView {...makeViewProps()} />);
    fireEvent.click(screen.getByRole('button', { name: /Routing & Sync/i }));

    const select = await screen.findByDisplayValue('Automatic (capability + cost)');
    const optionValues = Array.from(select.querySelectorAll('option')).map((o) => o.value);
    expect(optionValues).toEqual(['automatic', 'manual', 'economy', 'quality']);
    expect(optionValues).not.toContain('cheapest');
    expect(optionValues).not.toContain('fastest');
    expect(optionValues).not.toContain('best');

    fireEvent.change(select, { target: { value: 'economy' } });
    await waitFor(() => {
      const patch = calls.find((c) => c.method === 'PATCH' && c.url.endsWith('/api/settings'));
      expect(patch?.body).toEqual({ routingMode: 'economy' });
    });

    fireEvent.change(select, { target: { value: 'quality' } });
    await waitFor(() => {
      const patches = calls.filter((c) => c.method === 'PATCH' && c.url.endsWith('/api/settings'));
      expect(patches[patches.length - 1]?.body).toEqual({ routingMode: 'quality' });
    });
  });
});

describe('ActivityView outcome classification', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('does not count approved or allowed as failures, counts denied as failure, and badges partial', async () => {
    const now = new Date().toISOString();
    vi.stubGlobal(
      'fetch',
      vi.fn(() =>
        jsonResponse({
          executions: [],
          audit: [
            { id: '1', action: 'tool.a', category: 'shell', target: null, outcome: 'approved', detail: null, createdAt: now },
            { id: '2', action: 'tool.b', category: 'read_only', target: null, outcome: 'allowed', detail: null, createdAt: now },
            { id: '3', action: 'tool.c', category: 'file_modify', target: null, outcome: 'denied', detail: null, createdAt: now },
            { id: '4', action: 'google.disconnect', category: 'secret_access', target: null, outcome: 'partial', detail: null, createdAt: now },
          ],
        }),
      ),
    );

    render(<ActivityView {...makeViewProps()} />);
    expect(await screen.findByText('tool.a')).toBeInTheDocument();

    const failuresBtn = screen.getByRole('button', { name: /Failures\s*1/ });
    expect(failuresBtn).toBeInTheDocument();

    fireEvent.click(failuresBtn);
    expect(screen.getByText('tool.c')).toBeInTheDocument();
    expect(screen.queryByText('tool.a')).not.toBeInTheDocument();
    expect(screen.queryByText('tool.b')).not.toBeInTheDocument();
    expect(screen.queryByText('google.disconnect')).not.toBeInTheDocument();
  });
});

describe('ComputerView', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('renders honest unavailable state on non-Windows without fake previews', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn((input: RequestInfo | URL) => {
        if (String(input).endsWith('/api/computer/status')) {
          return jsonResponse({
            platform: 'linux',
            available: false,
            backend: 'unavailable on this platform',
            tools: [{ name: 'computer.screenshot', risk: 'medium', requiresApproval: true }],
          });
        }
        return jsonResponse({});
      }),
    );

    render(<ComputerView {...makeViewProps()} />);
    expect(await screen.findAllByText(/Unavailable on linux/i)).not.toHaveLength(0);
    expect(screen.getByText('computer.screenshot')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Capture Screenshot/i })).toBeDisabled();
    expect(screen.getByRole('button', { name: /Refresh Windows/i })).toBeDisabled();
  });

  it('renders windows and captured screenshot when backend is available', async () => {
    const dataUrl = 'data:image/png;base64,iVBORw0KGgo=';
    vi.stubGlobal(
      'fetch',
      vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        if (url.endsWith('/api/computer/status')) {
          return jsonResponse({
            platform: 'windows',
            available: true,
            backend: 'Windows UI Automation',
            tools: [{ name: 'computer.screenshot', risk: 'medium', requiresApproval: true }],
          });
        }
        if (url.endsWith('/api/computer/windows')) {
          return jsonResponse({
            windows: [
              { handle: 42, title: 'Notepad', className: 'Notepad', processId: 1234, visible: true },
            ],
          });
        }
        if (url.endsWith('/api/computer/screenshot') && init?.method === 'POST') {
          return jsonResponse({
            width: 1280,
            height: 720,
            dataUrl,
            capturedAt: new Date().toISOString(),
          });
        }
        return jsonResponse({});
      }),
    );

    render(<ComputerView {...makeViewProps()} />);
    expect(await screen.findByText('Windows UI Automation')).toBeInTheDocument();
    expect(await screen.findByText('1234')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Capture Screenshot/i }));
    const img = await screen.findByAltText(/Captured desktop screenshot/i);
    expect(img).toHaveAttribute('src', dataUrl);
  });
});

describe('AgentsView permission categories', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('exposes all 12 backend PermissionCategory values', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn((input: RequestInfo | URL) => {
        const url = String(input);
        if (url.endsWith('/api/tools')) return jsonResponse({ tools: [] });
        if (url.endsWith('/api/permissions')) return jsonResponse({ rules: [] });
        if (url.endsWith('/api/agents')) return jsonResponse({ agents: [] });
        return jsonResponse({});
      }),
    );

    render(<AgentsView {...makeViewProps()} />);
    const expected = [
      'read_only',
      'screenshot',
      'file_modify',
      'app_launch',
      'input_control',
      'shell',
      'network',
      'browser',
      'mcp',
      'voice',
      'secret_access',
      'admin',
    ];
    for (const cat of expected) {
      expect(await screen.findByText(cat)).toBeInTheDocument();
    }
    expect(screen.getByText(/apply immediately in memory/i)).toBeInTheDocument();
  });
});
