import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ViewProps } from '../App';
import type { Bootstrap, Conversation } from '../types';
import { ChatView } from './Chat';

function makeViewProps(overrides: Partial<ViewProps> = {}): ViewProps {
  const boot: Bootstrap = {
    snapshot: {
      version: '0.3.0',
      platform: 'linux',
      dataDir: '/tmp/kaal',
      conversations: 1,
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

describe('ChatView thread management', () => {
  let calls: { url: string; method: string; body: unknown }[] = [];
  const conv: Conversation = {
    id: 'conv-1',
    title: 'Roadmap thread',
    model: null,
    pinned: false,
    archived: false,
    messageCount: 0,
    createdAt: new Date().toISOString(),
    updatedAt: new Date().toISOString(),
  };

  beforeEach(() => {
    calls = [];
    Element.prototype.scrollTo = vi.fn();
    vi.stubGlobal(
      'fetch',
      vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        const method = init?.method ?? 'GET';
        calls.push({ url, method, body: init?.body ? JSON.parse(String(init.body)) : undefined });
        if (url.endsWith('/api/agents')) return jsonResponse({ agents: [] });
        if (url.includes('/messages')) return jsonResponse({ messages: [] });
        if (method === 'PATCH' && url.includes('/api/conversations/conv-1')) {
          return jsonResponse({ conversation: { ...conv, ...(init?.body ? JSON.parse(String(init.body)) : {}) } });
        }
        return jsonResponse({ conversations: [conv] });
      }),
    );
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('supports pinning and renaming a conversation via PATCH', async () => {
    render(<ChatView {...makeViewProps()} />);
    expect((await screen.findAllByText('Roadmap thread')).length).toBeGreaterThan(0);

    fireEvent.click(screen.getByRole('button', { name: 'Pin Roadmap thread' }));
    await waitFor(() => {
      const patch = calls.find((c) => c.method === 'PATCH' && c.url.endsWith('/api/conversations/conv-1'));
      expect(patch?.body).toEqual({ pinned: true });
    });

    fireEvent.click(screen.getByRole('button', { name: 'Rename Roadmap thread' }));
    const input = screen.getByDisplayValue('Roadmap thread');
    fireEvent.change(input, { target: { value: '   ' } });
    expect(screen.getByRole('button', { name: 'Save' })).toBeDisabled();
    fireEvent.change(input, { target: { value: 'Q1 Roadmap' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => {
      const renameCall = calls.find(
        (c) =>
          c.method === 'PATCH' &&
          typeof c.body === 'object' &&
          c.body !== null &&
          'title' in (c.body as Record<string, unknown>),
      );
      expect(renameCall?.body).toEqual({ title: 'Q1 Roadmap' });
    });
  });

  it('opens a confirmation modal before deleting a conversation', async () => {
    render(<ChatView {...makeViewProps()} />);
    await screen.findAllByText('Roadmap thread');

    fireEvent.click(screen.getByRole('button', { name: 'Delete Roadmap thread' }));
    expect(screen.getByRole('dialog', { name: 'Delete conversation?' })).toBeInTheDocument();
    expect(calls.some((c) => c.method === 'DELETE')).toBe(false);

    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(screen.queryByRole('dialog', { name: 'Delete conversation?' })).not.toBeInTheDocument();
  });
});
