import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { GoogleAccountView } from './GoogleAccount';
import type { GoogleAccountRow, GoogleFlowRow } from '../types';

const PERMISSIONS: GoogleAccountRow['permissions'] = [
  { scope: 'openid', label: 'Basic Google profile (name, email, picture)', granted: true, service: null },
  { scope: 'email', label: 'Basic Google profile (name, email, picture)', granted: true, service: null },
  { scope: 'profile', label: 'Basic Google profile (name, email, picture)', granted: true, service: null },
  {
    scope: 'https://www.googleapis.com/auth/gmail.modify',
    label: 'Gmail: read, search, draft and send mail',
    granted: true,
    service: 'gmail',
  },
  {
    scope: 'https://www.googleapis.com/auth/drive.readonly',
    label: 'Google Drive: read metadata and file names',
    granted: false,
    service: 'google_drive',
  },
  {
    scope: 'https://www.googleapis.com/auth/calendar',
    label: 'Google Calendar: read and create events',
    granted: false,
    service: 'google_calendar',
  },
  {
    scope: 'https://www.googleapis.com/auth/spreadsheets',
    label: 'Google Sheets: read and append rows',
    granted: false,
    service: 'google_sheets',
  },
];

function account(overrides: Partial<GoogleAccountRow> = {}): GoogleAccountRow {
  return {
    configured: true,
    clientId: '123-abc.apps.googleusercontent.com',
    clientSource: 'saved',
    hasClientSecret: true,
    configError: null,
    connected: false,
    status: 'disconnected',
    email: null,
    name: null,
    picture: null,
    scopes: ['openid', 'email', 'profile'],
    permissions: PERMISSIONS.map((permission) => ({ ...permission, granted: false })),
    services: [
      {
        kind: 'gmail',
        name: 'Gmail',
        description: 'Gmail: read, search, draft and send mail',
        scopes: ['https://www.googleapis.com/auth/gmail.modify'],
        authorized: false,
        connected: false,
        status: 'not_authorized',
        actions: [],
        integrationId: null,
        lastError: null,
      },
      {
        kind: 'google_drive',
        name: 'Google Drive',
        description: 'Google Drive: read metadata and file names',
        scopes: ['https://www.googleapis.com/auth/drive.readonly'],
        authorized: false,
        connected: false,
        status: 'not_authorized',
        actions: [],
        integrationId: null,
        lastError: null,
      },
      {
        kind: 'google_calendar',
        name: 'Google Calendar',
        description: 'Google Calendar: read and create events',
        scopes: ['https://www.googleapis.com/auth/calendar'],
        authorized: false,
        connected: false,
        status: 'not_authorized',
        actions: [],
        integrationId: null,
        lastError: null,
      },
      {
        kind: 'google_sheets',
        name: 'Google Sheets',
        description: 'Google Sheets: read and append rows',
        scopes: ['https://www.googleapis.com/auth/spreadsheets'],
        authorized: false,
        connected: false,
        status: 'not_authorized',
        actions: [],
        integrationId: null,
        lastError: null,
      },
    ],
    connectedAt: null,
    checkedAt: null,
    lastError: null,
    permissionsUrl: 'https://myaccount.google.com/permissions',
    ...overrides,
  };
}

interface FetchCall {
  url: string;
  method: string;
  body: unknown;
}

let calls: FetchCall[] = [];
let accountResponse: GoogleAccountRow = account();

function respond(body: unknown, status = 200) {
  return Promise.resolve(
    new Response(JSON.stringify(body), {
      status,
      headers: { 'Content-Type': 'application/json' },
    }),
  );
}

beforeEach(() => {
  calls = [];
  accountResponse = account();
  vi.stubGlobal(
    'fetch',
    vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === 'string' ? input : input.toString();
      const method = init?.method ?? 'GET';
      const body = init?.body ? JSON.parse(String(init.body)) : undefined;
      calls.push({ url, method, body });
      if (url.endsWith('/api/google/account')) {
        return respond(accountResponse);
      }
      if (url.endsWith('/api/google/connect')) {
        const flow: GoogleFlowRow = {
          id: 'flow-1',
          status: 'pending',
          purpose: 'Connect a Google account',
          email: null,
          services: [],
          error: null,
          openError: null,
          authUrl: 'https://accounts.google.com/o/oauth2/v2/auth?state=abc',
          redirectUri: 'http://127.0.0.1:49152/oauth2callback',
          startedAt: new Date().toISOString(),
        };
        return respond(flow);
      }
      if (url.includes('/api/google/services/') && url.endsWith('/authorize')) {
        const flow: GoogleFlowRow = {
          id: 'flow-2',
          status: 'pending',
          purpose: 'Authorize Gmail',
          email: null,
          services: ['gmail'],
          error: null,
          openError: null,
          authUrl: 'https://accounts.google.com/o/oauth2/v2/auth?state=def',
          redirectUri: 'http://127.0.0.1:49153/oauth2callback',
          startedAt: new Date().toISOString(),
        };
        return respond(flow);
      }
      return respond({ error: { message: `unexpected ${url}` } }, 404);
    }),
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const notify = vi.fn();
const refresh = vi.fn(async () => undefined);

describe('GoogleAccountView', () => {
  it('keeps manual OAuth client fields tucked behind Advanced when unconfigured', async () => {
    accountResponse = account({
      configured: false,
      clientId: null,
      clientSource: null,
      hasClientSecret: false,
      configError: 'Google sign-in needs an OAuth client id.',
    });
    render(<GoogleAccountView notify={notify} refresh={refresh} />);
    await screen.findByText(/One-click Google sign-in requires a KAAL-managed OAuth app/i);
    // Open the Advanced self-hosted developer disclosure to configure a custom client.
    fireEvent.click(screen.getByText(/Advanced: Self-hosted \/ Developer OAuth client/i));
    expect(screen.getByPlaceholderText(/apps\.googleusercontent\.com/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Save client' })).toBeInTheDocument();
    // No connect button until a client id exists.
    expect(screen.queryByRole('button', { name: /Connect Google/ })).not.toBeInTheDocument();
  });

  it('shows the connected email, granted permissions and services', async () => {
    accountResponse = account({
      connected: true,
      status: 'connected',
      email: 'me@example.com',
      name: 'KAAL Tester',
      connectedAt: new Date().toISOString(),
      checkedAt: new Date().toISOString(),
      scopes: ['openid', 'email', 'profile', 'https://www.googleapis.com/auth/gmail.modify'],
      permissions: PERMISSIONS,
    });
    render(<GoogleAccountView notify={notify} refresh={refresh} />);
    expect(await screen.findByText('me@example.com')).toBeInTheDocument();
    expect(screen.getByText('Gmail')).toBeInTheDocument();
    expect(screen.getByText('Google Drive')).toBeInTheDocument();
    expect(screen.getByText('Google Calendar')).toBeInTheDocument();
    expect(screen.getAllByText(/Gmail: read, search, draft and send mail/).length).toBeGreaterThan(0);
    expect(screen.getByRole('button', { name: 'Disconnect' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Manage at Google' })).toHaveAttribute(
      'href',
      'https://myaccount.google.com/permissions',
    );
    expect(screen.getByText('Verify now')).toBeInTheDocument();
  });

  it('starts a basic sign-in that asks for identity scopes only', async () => {
    render(<GoogleAccountView notify={notify} refresh={refresh} />);
    const connect = await screen.findByRole('button', { name: /Connect Google/ });
    fireEvent.click(connect);
    await waitFor(() => {
      const call = calls.find((entry) => entry.url.endsWith('/api/google/connect'));
      expect(call).toBeDefined();
      expect(call?.method).toBe('POST');
      expect(call?.body).toEqual({ services: [] });
    });
    expect(await screen.findByText(/Waiting for your browser/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Cancel' })).toBeInTheDocument();
  });

  it('adds a service permission through its own authorization', async () => {
    accountResponse = account({
      connected: true,
      status: 'connected',
      email: 'me@example.com',
      permissions: PERMISSIONS.map((permission) => ({
        ...permission,
        granted: permission.service === null,
      })),
      services: account().services.map((service) => ({ ...service })),
    });
    render(<GoogleAccountView notify={notify} refresh={refresh} />);
    await screen.findByText('me@example.com');
    const authorize = screen.getAllByRole('button', { name: 'Authorize' });
    expect(authorize).toHaveLength(4);
    fireEvent.click(authorize[0]!);
    await waitFor(() => {
      expect(calls.some((entry) => entry.url.endsWith('/api/google/services/gmail/authorize'))).toBe(
        true,
      );
    });
  });

  it('reports a failed sign-in instead of claiming success', async () => {
    render(<GoogleAccountView notify={notify} refresh={refresh} />);
    const connect = await screen.findByRole('button', { name: /Connect Google/ });
    fireEvent.click(connect);
    await screen.findByText(/Waiting for your browser/);
    // The flow failed provider side; the panel must say so after polling.
    vi.stubGlobal(
      'fetch',
      vi.fn((input: RequestInfo | URL) => {
        const url = typeof input === 'string' ? input : input.toString();
        if (url.includes('/api/google/flows/')) {
          return respond({
            id: 'flow-1',
            status: 'error',
            purpose: 'Connect a Google account',
            email: null,
            services: [],
            error: 'Google rejected the sign-in code (400): invalid_grant',
            openError: null,
            authUrl: 'https://accounts.google.com/x',
            redirectUri: 'http://127.0.0.1:1/oauth2callback',
            startedAt: new Date().toISOString(),
          });
        }
        return respond(account());
      }),
    );
    await waitFor(
      () => {
        expect(notify).toHaveBeenCalledWith(
          expect.stringContaining('invalid_grant'),
          'error',
        );
      },
      { timeout: 4000 },
    );
  });
});
