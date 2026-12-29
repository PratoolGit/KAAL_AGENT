import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setToken } from './api';
import App from './App';
import type { ApprovalRow, Bootstrap } from './types';

function jsonResponse(payload: unknown, status = 200) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status,
      headers: { 'Content-Type': 'application/json' },
    }),
  );
}

describe('App bootstrap lifecycle', () => {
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
      defaultModel: 'mock-model',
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
    providers: [
      {
        id: 'p1',
        kind: 'local',
        name: 'Local Mock',
        baseUrl: 'http://127.0.0.1:18081/v1',
        enabled: true,
        hasKey: false,
        models: [],
      },
    ],
    models: [],
    toolCount: 4,
    capabilities: { platform: 'linux', computer: false, credentialManager: false },
  };

  let calls: { url: string; method: string; body: unknown }[] = [];
  let approvals: ApprovalRow[] = [];

  beforeEach(() => {
    calls = [];
    approvals = [];
    setToken('test-token');
    vi.stubGlobal(
      'fetch',
      vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        const method = init?.method ?? 'GET';
        calls.push({ url, method, body: init?.body ? JSON.parse(String(init.body)) : undefined });
        if (url.endsWith('/api/bootstrap')) return jsonResponse(boot);
        if (url.endsWith('/api/stop') && method === 'POST') {
          return jsonResponse({ stopped: true, cancelledRuns: 2, stoppedMcpServers: 1 });
        }
        if (url.includes('/api/approvals/') && method === 'POST') {
          return jsonResponse({ status: 'approved', executed: true });
        }
        if (url.includes('/api/approvals')) return jsonResponse({ approvals });
        if (url.includes('/api/conversations')) return jsonResponse({ conversations: [] });
        if (url.includes('/api/tasks')) return jsonResponse({ tasks: [] });
        if (url.includes('/api/integrations')) return jsonResponse({ catalog: [], configured: [] });
        if (url.includes('/api/activity')) return jsonResponse({ executions: [], audit: [] });
        if (url.includes('/api/automations')) return jsonResponse({ automations: [] });
        if (url.includes('/api/voice/status')) return jsonResponse({ openaiKey: false });
        return jsonResponse({});
      }),
    );
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('transitions from loading to Home without hook errors and sets document title', async () => {
    render(<App />);
    expect(await screen.findByText(/What should we do\?/)).toBeInTheDocument();
    expect(document.title).toBe('Home — KAAL');
  });

  it('Emergency Stop button calls POST /api/stop and surfaces feedback', async () => {
    render(<App />);
    await screen.findByText(/What should we do\?/);
    fireEvent.click(screen.getByRole('button', { name: 'Emergency Stop' }));
    await waitFor(() => {
      expect(calls.some((c) => c.method === 'POST' && c.url.endsWith('/api/stop'))).toBe(true);
    });
    expect(await screen.findByText('Stopped 2 active run(s), 1 MCP server(s)')).toBeInTheDocument();
  });

  it('sends actionHash when deciding an approval', async () => {
    approvals = [
      {
        id: 'app-1',
        taskId: 't-1',
        stepId: 's-1',
        tool: 'shell.exec',
        arguments: { command: 'ls' },
        category: 'shell',
        risk: 'high',
        summary: 'List files',
        actionHash: 'abcdef1234567890fedcba',
        status: 'pending',
        createdAt: new Date().toISOString(),
        decidedAt: null,
      },
    ];
    render(<App />);
    expect(await screen.findByText(/hash: abcdef123456/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Approve shell.exec' }));
    await waitFor(() => {
      const post = calls.find((c) => c.method === 'POST' && c.url.endsWith('/api/approvals/app-1'));
      expect(post?.body).toEqual({ decision: 'approve', actionHash: 'abcdef1234567890fedcba' });
    });
  });
});
