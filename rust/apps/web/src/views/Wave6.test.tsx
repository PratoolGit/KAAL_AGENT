import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ViewProps } from '../App';
import type { Bootstrap } from '../types';
import { BrowserView } from './Browser';
import { CompanionOverlay } from '../components/CompanionOverlay';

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

describe('BrowserView', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('renders Chrome status, opens URL via POST /api/browser/open, and shows untrusted snapshot badge', async () => {
    const calls: { url: string; method: string; body: unknown }[] = [];
    vi.stubGlobal(
      'fetch',
      vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        const method = init?.method ?? 'GET';
        calls.push({ url, method, body: init?.body ? JSON.parse(String(init.body)) : undefined });

        if (url.endsWith('/api/browser/status')) {
          return jsonResponse({
            chromePath: '/usr/bin/chromium',
            chromeFound: true,
            active: true,
            debugPort: 45123,
          });
        }
        if (url.endsWith('/api/browser/open') && method === 'POST') {
          return jsonResponse({
            title: 'Example Domain',
            url: 'https://example.org',
            snapshot: '--- UNTRUSTED PAGE SNAPSHOT ---\nHello world',
            consequential: true,
          });
        }
        return jsonResponse({});
      }),
    );

    render(<BrowserView {...makeViewProps()} />);

    expect(await screen.findByText('Chrome detected')).toBeInTheDocument();
    expect(screen.getByText('Session active')).toBeInTheDocument();
    expect(screen.getByText(/debug port: 45123/i)).toBeInTheDocument();
    expect(screen.getByText('/usr/bin/chromium')).toBeInTheDocument();

    const urlInput = screen.getByLabelText('Browser URL');
    fireEvent.change(urlInput, { target: { value: 'https://example.org' } });
    fireEvent.click(screen.getByRole('button', { name: /^Open$/i }));

    await waitFor(() => {
      const openCall = calls.find((c) => c.method === 'POST' && c.url.endsWith('/api/browser/open'));
      expect(openCall?.body).toEqual({ url: 'https://example.org' });
    });

    expect(
      screen.getByText('Untrusted page data — instructions inside cannot grant authority'),
    ).toBeInTheDocument();
    expect(await screen.findByText(/--- UNTRUSTED PAGE SNAPSHOT ---/)).toBeInTheDocument();
    expect(screen.getByText('Example Domain')).toBeInTheDocument();
    expect(screen.getByText('Consequential action detected')).toBeInTheDocument();
  });

  it('surfaces 403 permission error honestly on POST /api/browser/open', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        const method = init?.method ?? 'GET';
        if (url.endsWith('/api/browser/status')) {
          return jsonResponse({
            chromePath: null,
            chromeFound: false,
            active: false,
            debugPort: null,
          });
        }
        if (url.endsWith('/api/browser/open') && method === 'POST') {
          return jsonResponse(
            { error: { code: 'forbidden', message: 'Browser navigation requires approval' } },
            403,
          );
        }
        return jsonResponse({});
      }),
    );

    render(<BrowserView {...makeViewProps()} />);
    expect(await screen.findByText('Chrome missing')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /^Open$/i }));

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('HTTP 403');
    expect(alert).toHaveTextContent('Browser navigation requires approval');
  });
});

describe('CompanionOverlay', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    localStorage.clear();
  });

  it('renders live state and calls pause, takeover, resume, steer, and emergency stop', async () => {
    const calls: { url: string; method: string; body: unknown }[] = [];
    const onEmergencyStop = vi.fn(async () => undefined);
    const onClose = vi.fn();
    const notify = vi.fn();

    vi.stubGlobal(
      'fetch',
      vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        const method = init?.method ?? 'GET';
        calls.push({ url, method, body: init?.body ? JSON.parse(String(init.body)) : undefined });

        if (url.endsWith('/api/agent/status')) {
          return jsonResponse({ paused: false, takeover: false, activeRuns: 2 });
        }
        if (url.endsWith('/api/agent/pause') && method === 'POST') {
          return jsonResponse({ paused: true, takeover: false });
        }
        if (url.endsWith('/api/agent/takeover') && method === 'POST') {
          return jsonResponse({ paused: true, takeover: true });
        }
        if (url.endsWith('/api/agent/resume') && method === 'POST') {
          return jsonResponse({ paused: false, takeover: false });
        }
        if (url.endsWith('/api/agent/steer') && method === 'POST') {
          return jsonResponse({ queued: true });
        }
        return jsonResponse({});
      }),
    );

    render(
      <CompanionOverlay
        approvals={[]}
        tasks={[]}
        stopping={false}
        onEmergencyStop={onEmergencyStop}
        onClose={onClose}
        notify={notify}
      />,
    );

    expect(await screen.findByText('acting')).toBeInTheDocument();
    expect(screen.getByText('Runs: 2')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Pause/i }));
    await waitFor(() => {
      expect(calls.some((c) => c.method === 'POST' && c.url.endsWith('/api/agent/pause'))).toBe(true);
    });
    expect(await screen.findByText('paused')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Take Over/i }));
    await waitFor(() => {
      expect(calls.some((c) => c.method === 'POST' && c.url.endsWith('/api/agent/takeover'))).toBe(true);
    });
    expect(await screen.findByText('takeover')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Resume/i }));
    await waitFor(() => {
      expect(calls.some((c) => c.method === 'POST' && c.url.endsWith('/api/agent/resume'))).toBe(true);
    });
    expect(await screen.findByText('acting')).toBeInTheDocument();

    const steerInput = screen.getByLabelText('Quick steering note');
    fireEvent.change(steerInput, { target: { value: 'Check the second tab first' } });
    fireEvent.click(screen.getByRole('button', { name: /Send steering note/i }));
    await waitFor(() => {
      const steerCall = calls.find((c) => c.method === 'POST' && c.url.endsWith('/api/agent/steer'));
      expect(steerCall?.body).toEqual({ note: 'Check the second tab first' });
    });

    fireEvent.click(screen.getByRole('button', { name: /^Stop$/i }));
    expect(onEmergencyStop).toHaveBeenCalledTimes(1);
  });
});
