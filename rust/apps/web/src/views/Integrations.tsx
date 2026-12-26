import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../api';
import type { IntegrationCatalogRow, IntegrationRow, OAuthProviderRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, ConfirmModal, Empty, Field, Modal, Panel, SearchInput, formatTime } from '../components/ui';
import { Icon } from '../icons';
import { GoogleAccountView } from './GoogleAccount';

interface CatalogLoad {
  catalog: IntegrationCatalogRow[];
  configured: IntegrationRow[];
}

type Tab = 'signin' | 'token';

const SETUP: Record<string, string[]> = {
  github: ['Create a fine-grained PAT with the scopes you need and paste it below.'],
  whatsapp: [
    'In Meta Business Suite open WhatsApp → API Setup.',
    'Paste the system-user token and the phone number id.',
    'KAAL checks the phone-number node before marking the account connected.',
  ],
  mongodb: ['Paste a connection string (mongodb+srv://…) and the database name.'],
  postgresql: ['Paste a libpq URL. Tools issue read-only queries and cap rows with max_rows.'],
  onedrive: ['Create a Microsoft Entra app with delegated Files.ReadWrite, then sign in below.'],
  dropbox: ['Create a Dropbox app with files.content.write and files.metadata.read.'],
  rest_api: ['Provide an https base URL and a bearer token or API key header.'],
};

const OAUTH_KINDS = new Set(['onedrive', 'dropbox']);

/** Google services are authorized through the connected Google account. */
const GOOGLE_KINDS = new Set(['gmail', 'google_drive', 'google_calendar', 'google_sheets']);

const STATUS_TONE: Record<string, 'green' | 'amber' | 'red' | 'default' | 'cyan'> = {
  connected: 'green',
  connecting: 'cyan',
  expired: 'amber',
  error: 'red',
  disconnected: 'default',
  disabled: 'default',
};

const STATUS_LABEL: Record<string, string> = {
  connected: 'Connected',
  connecting: 'Connecting',
  expired: 'Needs re-auth',
  error: 'Error',
  disconnected: 'Not connected',
  disabled: 'Disabled',
};

export function IntegrationsView({ notify, refresh }: ViewProps) {
  const [catalog, setCatalog] = useState<IntegrationCatalogRow[]>([]);
  const [configured, setConfigured] = useState<IntegrationRow[]>([]);
  const [oauthKinds, setOauthKinds] = useState<Set<string>>(new Set());
  const [target, setTarget] = useState<IntegrationCatalogRow | null>(null);
  const [editing, setEditing] = useState<IntegrationRow | null>(null);
  const [tab, setTab] = useState<Tab>('signin');
  const [settings, setSettings] = useState<Record<string, string>>({});
  const [secret, setSecret] = useState('');
  const [clientId, setClientId] = useState('');
  const [clientSecret, setClientSecret] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const [pendingKind, setPendingKind] = useState<string | null>(null);
  const [verifyingId, setVerifyingId] = useState<string | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [confirmRemove, setConfirmRemove] = useState<IntegrationRow | null>(null);
  const [removing, setRemoving] = useState(false);
  const popup = useRef<Window | null>(null);

  const load = useCallback(async () => {
    const [data, providers] = await Promise.all([
      api.get<CatalogLoad>('/integrations'),
      api
        .get<{ providers: OAuthProviderRow[] }>('/integrations/oauth/providers')
        .catch(() => ({ providers: [] })),
    ]);
    setCatalog(data.catalog);
    setConfigured(data.configured);
    setOauthKinds(new Set(providers.providers.map((provider) => provider.kind)));
    setLoadError(null);
  }, []);

  useEffect(() => {
    void load().catch((error: Error) => {
      setLoadError(error.message);
      notify(error.message, 'error');
    });
  }, [load, notify]);

  const [search, setSearch] = useState('');
  const [category, setCategory] = useState<'all' | 'oauth' | 'developer' | 'databases' | 'messaging'>('all');

  const kindIcon = (kind: string) => {
    switch (kind) {
      case 'github':
        return 'terminal';
      case 'mongodb':
      case 'postgresql':
        return 'database';
      case 'whatsapp':
        return 'chat';
      case 'onedrive':
      case 'dropbox':
        return 'layers';
      case 'rest_api':
        return 'globe';
      default:
        return 'integrations';
    }
  };

  const kindCategory = (kind: string): 'oauth' | 'developer' | 'databases' | 'messaging' => {
    if (OAUTH_KINDS.has(kind)) return 'oauth';
    if (kind === 'mongodb' || kind === 'postgresql') return 'databases';
    if (kind === 'whatsapp') return 'messaging';
    return 'developer';
  };

  // While a sign-in window is open, poll the backend directly so we never read stale state.
  useEffect(() => {
    if (!pendingKind) return;
    const timer = window.setInterval(() => {
      void api
        .get<CatalogLoad>('/integrations')
        .then(async (data) => {
          setCatalog(data.catalog);
          setConfigured(data.configured);
          const row = data.configured.find((item) => item.kind === pendingKind);
          if (!row) return;
          setPendingKind(null);
          popup.current?.close();
          popup.current = null;
          if (row.connected) {
            notify(`${row.name} connected and verified`);
          } else {
            notify(row.lastError ?? `${row.name} could not be verified`, 'error');
          }
          await refresh();
        })
        .catch(() => undefined);
    }, 1500);
    return () => window.clearInterval(timer);
  }, [pendingKind, notify, refresh]);

  const open = (entry: IntegrationCatalogRow, existing?: IntegrationRow) => {
    setTarget(entry);
    setEditing(existing ?? null);
    setSettings(existing?.settings ?? {});
    setSecret('');
    setClientId(existing?.settings.client_id ?? '');
    setClientSecret('');
    setTab(OAUTH_KINDS.has(entry.kind) ? 'signin' : 'token');
  };

  const close = () => {
    setTarget(null);
    setEditing(null);
    setSecret('');
    setClientSecret('');
    setSettings({});
  };

  const connectWithToken = async () => {
    if (!target) return;
    setBusy('token');
    try {
      const result = await api.post<{
        connected: boolean;
        integration: IntegrationRow;
        error: string | null;
        detail: string | null;
      }>(
        '/integrations',
        {
          id: editing?.id,
          kind: target.kind,
          name: editing?.name ?? target.name,
          settings,
          secret: secret.trim() || undefined,
        },
      );
      if (result.connected) {
        notify(`${result.integration.name} verified${result.detail ? ` · ${result.detail}` : ''}`);
        close();
      } else {
        notify(result.error ?? 'The provider rejected the credentials', 'error');
      }
      await load();
      await refresh();
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setBusy(null);
    }
  };

  const startOAuth = async () => {
    if (!target) return;
    const redirectUri = `${window.location.origin}/api/integrations/oauth/callback`;
    setBusy('oauth');
    try {
      const started = await api.post<{ url: string }>('/integrations/oauth/start', {
        kind: target.kind,
        clientId,
        clientSecret,
        redirectUri,
        settings,
      });
      popup.current = window.open(started.url, 'kaal-oauth', 'width=520,height=680');
      setPendingKind(target.kind);
      setBusy(null);
      if (!popup.current) {
        notify(
          'The sign-in window was blocked. Allow pop-ups for KAAL, or use the token tab instead.',
          'error',
        );
      }
    } catch (error) {
      setBusy(null);
      notify((error as Error).message, 'error');
    }
  };

  const test = async (row: IntegrationRow) => {
    setVerifyingId(row.id);
    try {
      const result = await api.post<{ ok: boolean; detail: string | null; error: string | null }>(
        `/integrations/${row.id}/test`,
      );
      if (result.ok) notify(result.detail ?? `${row.name} responded`);
      else notify(result.error ?? `${row.name} did not respond`, 'error');
      await load();
      await refresh();
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setVerifyingId(null);
    }
  };

  const disconnect = async (row: IntegrationRow) => {
    try {
      await api.post(`/integrations/${row.id}/disconnect`);
      notify(`${row.name} disconnected — its stored secret was deleted`);
      await load();
      await refresh();
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const removeConfirmed = async () => {
    if (!confirmRemove) return;
    setRemoving(true);
    try {
      await api.delete(`/integrations/${confirmRemove.id}`);
      notify(`${confirmRemove.name} removed`);
      setConfirmRemove(null);
      await load();
      await refresh();
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setRemoving(false);
    }
  };

  const catalogEntry = (kind: string) => catalog.find((entry) => entry.kind === kind);
  const supportsOAuth = target ? oauthKinds.has(target.kind) : false;

  const q = search.trim().toLowerCase();
  const visibleCatalog = catalog.filter(
    (entry) =>
      !GOOGLE_KINDS.has(entry.kind) &&
      (category === 'all' || kindCategory(entry.kind) === category) &&
      (!q ||
        entry.name.toLowerCase().includes(q) ||
        entry.description.toLowerCase().includes(q) ||
        entry.auth.toLowerCase().includes(q)),
  );
  const visibleConfigured = configured.filter((row) => !GOOGLE_KINDS.has(row.kind));

  const connectedCount = configured.filter((r) => r.status === 'connected').length;
  const errorCount = configured.filter((r) => r.status === 'error').length;
  const disconnectedCount = configured.filter((r) => r.status === 'disconnected').length;
  const actionCount = configured.reduce((sum, row) => sum + row.actions.length, 0);

  return (
    <div className="stack">
      <GoogleAccountView notify={notify} refresh={refresh} />

      {loadError && (
        <div className="banner error" role="alert">
          <Icon name="alert" size={15} />
          <span className="grow">Could not load integrations: {loadError}</span>
          <button type="button" className="btn small" onClick={() => void load()}>
            Retry
          </button>
        </div>
      )}

      <div className="stat-strip cols-4">
        <div className="stat-strip-item" style={{ cursor: 'default' }}>
          <span className="stat-strip-label">Connected</span>
          <span className="stat-strip-value" style={{ color: connectedCount > 0 ? 'var(--green)' : undefined }}>
            {connectedCount}
          </span>
        </div>
        <div className="stat-strip-item" style={{ cursor: 'default' }}>
          <span className="stat-strip-label">Needs attention</span>
          <span className="stat-strip-value" style={{ color: errorCount > 0 ? 'var(--red)' : undefined }}>
            {errorCount}
          </span>
        </div>
        <div className="stat-strip-item" style={{ cursor: 'default' }}>
          <span className="stat-strip-label">Disconnected</span>
          <span className="stat-strip-value">{disconnectedCount}</span>
        </div>
        <div className="stat-strip-item" style={{ cursor: 'default' }}>
          <span className="stat-strip-label">Agent actions</span>
          <span className="stat-strip-value">{actionCount}</span>
        </div>
      </div>

      {visibleConfigured.length > 0 && (
        <Panel
          title="Other connected accounts"
          subtitle="Secrets live in Windows Credential Manager and never reach the page"
          tight
        >
          <div className="grid cols-2 stagger">
            {visibleConfigured.map((row) => (
              <article
                key={row.id}
                className={`integration-card ${row.connected ? 'connected' : ''}`}
              >
                <div className="integration-head">
                  <div className="icon-tile">
                    <Icon name={kindIcon(row.kind)} size={15} />
                  </div>
                  <div className="grow">
                    <div className="list-title">{row.name}</div>
                    <div className="list-meta">
                      {catalogEntry(row.kind)?.name ?? row.kind} · checked{' '}
                      {formatTime(row.lastCheckedAt)}
                    </div>
                  </div>
                  <span className={`status-pill badge ${STATUS_TONE[row.status] ?? ''}`}>
                    <span className={`dot ${row.connected ? '' : row.status === 'expired' ? 'warn' : 'off'}`} />
                    {STATUS_LABEL[row.status] ?? row.status}
                  </span>
                </div>

                {row.lastError && (
                  <div className="banner" style={{ fontSize: 11 }}>
                    <Icon name="x" size={13} />
                    <span>{row.lastError}</span>
                  </div>
                )}

                <div className="row" style={{ gap: 5 }}>
                  <span className="chip">{row.actions.length} actions</span>
                  {Object.entries(row.settings)
                    .slice(0, 2)
                    .map(([key, value]) => (
                      <span className="chip mono" key={key}>
                        {key}={truncate(value)}
                      </span>
                    ))}
                </div>

                <div className="row" style={{ gap: 6 }}>
                  <button
                    className="btn small"
                    disabled={verifyingId === row.id}
                    onClick={() => void test(row)}
                  >
                    {verifyingId === row.id ? 'Testing…' : 'Test'}
                  </button>
                  <button
                    className="btn small"
                    onClick={() => {
                      const entry = catalogEntry(row.kind);
                      if (entry) open(entry, row);
                    }}
                  >
                    {row.connected ? 'Edit' : 'Reconnect'}
                  </button>
                  {row.hasCredential && (
                    <button className="btn small ghost" onClick={() => void disconnect(row)}>
                      Disconnect
                    </button>
                  )}
                  <div className="grow" />
                  <button
                    type="button"
                    className="icon-btn"
                    aria-label={`Remove ${row.name}`}
                    onClick={() => setConfirmRemove(row)}
                  >
                    <Icon name="trash" size={13} />
                  </button>
                </div>
              </article>
            ))}
          </div>
        </Panel>
      )}

      <Panel
        title="Marketplace catalog"
        subtitle="Each connection is verified against the provider's own endpoint"
        actions={
          <SearchInput
            value={search}
            onChange={setSearch}
            placeholder="Search integrations…"
            ariaLabel="Search integrations"
          />
        }
        tight
      >
        <div className="cat-tabs" style={{ marginBottom: 14 }} role="tablist" aria-label="Integration categories">
          {(
            [
              { id: 'all', label: 'All' },
              { id: 'oauth', label: 'OAuth / Cloud' },
              { id: 'developer', label: 'Developer & API' },
              { id: 'databases', label: 'Databases' },
              { id: 'messaging', label: 'Messaging' },
            ] as const
          ).map((tabItem) => (
            <button
              key={tabItem.id}
              type="button"
              role="tab"
              aria-selected={category === tabItem.id}
              className={`cat-tab ${category === tabItem.id ? 'active' : ''}`}
              onClick={() => setCategory(tabItem.id)}
            >
              {tabItem.label}
            </button>
          ))}
        </div>

        {visibleCatalog.length === 0 ? (
          <Empty
            title={catalog.length === 0 ? 'Loading connectors' : 'No matching connectors'}
            icon="integrations"
            action={
              (search || category !== 'all') && (
                <button
                  type="button"
                  className="btn small"
                  onClick={() => {
                    setSearch('');
                    setCategory('all');
                  }}
                >
                  Clear filters
                </button>
              )
            }
          />
        ) : (
          <div className="grid cols-3 stagger">
            {visibleCatalog.map((entry) => {
              const rows = configured.filter((row) => row.kind === entry.kind);
              const connected = rows.some((row) => row.connected);
              const steps = SETUP[entry.kind] ?? [];
              return (
                <article className="integration-card" key={entry.kind}>
                  <div className="integration-head">
                    <div className="icon-tile">
                      <Icon name={connected ? 'check' : kindIcon(entry.kind)} size={15} />
                    </div>
                    <div className="grow">
                      <div className="list-title">{entry.name}</div>
                      <div className="list-meta">{entry.auth}</div>
                    </div>
                    {connected && <Badge tone="green">in use</Badge>}
                  </div>
                  <p className="hint" style={{ minHeight: 34 }}>
                    {entry.description}
                  </p>
                  {steps.length > 0 && (
                    <details>
                      <summary className="small muted" style={{ cursor: 'pointer' }}>
                        Setup
                      </summary>
                      <ol className="hint" style={{ paddingLeft: 16, margin: '6px 0 0' }}>
                        {steps.map((step) => (
                          <li key={step}>{step}</li>
                        ))}
                      </ol>
                    </details>
                  )}
                  <div className="row">
                    <button className="btn small" onClick={() => open(entry)}>
                      <Icon name="plus" size={12} /> {connected ? 'Add another' : 'Connect'}
                    </button>
                    <span className="small dim">
                      {entry.settings.length > 0 ? entry.settings.join(' · ') : 'no settings'}
                    </span>
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </Panel>

      {target && (
        <Modal
          title={`${editing ? 'Reconnect' : 'Connect'} ${target.name}`}
          subtitle={target.auth}
          onClose={close}
        >
          <div className="stack">
            {supportsOAuth && (
              <div className="segmented" style={{ alignSelf: 'flex-start' }}>
                <button
                  className={`segment ${tab === 'signin' ? 'active' : ''}`}
                  onClick={() => setTab('signin')}
                >
                  Sign in with {target.name}
                </button>
                <button
                  className={`segment ${tab === 'token' ? 'active' : ''}`}
                  onClick={() => setTab('token')}
                >
                  Paste a token
                </button>
              </div>
            )}

            {target.settings
              .filter((key) => !(supportsOAuth && (key === 'client_id' || key === 'client_secret')))
              .map((key) => (
                <Field key={key} label={key}>
                  <input
                    className="input"
                    value={settings[key] ?? ''}
                    onChange={(event) => setSettings({ ...settings, [key]: event.target.value })}
                    placeholder={placeholderFor(key)}
                  />
                </Field>
              ))}

            {tab === 'signin' && supportsOAuth && (
              <>
                <div className={`banner ${clientId.trim() && clientSecret.trim() ? 'info' : 'warn'}`}>
                  <Icon name="shield" size={16} />
                  <span>
                    {clientId.trim() && clientSecret.trim()
                      ? `Ready to sign in to ${target.name} via browser OAuth 2.0 + PKCE. Tokens stay in your OS credential vault.`
                      : `One-click ${target.name} sign-in requires hosted app credentials, which aren't bundled in unsigned community builds. Switch to "Paste a token" for quick setup, or provide self-hosted OAuth credentials below.`}
                  </span>
                </div>
                <details open={!clientId.trim() || !clientSecret.trim()}>
                  <summary className="small muted" style={{ cursor: 'pointer', fontWeight: 500 }}>
                    Self-hosted / Developer OAuth app credentials
                  </summary>
                  <div className="stack" style={{ gap: 10, marginTop: 10 }}>
                    <Field label="OAuth client id" hint="From your provider's app console.">
                      <input
                        className="input"
                        value={clientId}
                        onChange={(event) => setClientId(event.target.value)}
                      />
                    </Field>
                    <Field label="OAuth client secret">
                      <input
                        className="input"
                        type="password"
                        value={clientSecret}
                        onChange={(event) => setClientSecret(event.target.value)}
                      />
                    </Field>
                    <div className="hint">
                      Allowed redirect URI:{' '}
                      <span className="mono">
                        {window.location.origin}/api/integrations/oauth/callback
                      </span>
                    </div>
                  </div>
                </details>
              </>
            )}

            {tab === 'token' && (
              <Field
                label="Secret"
                hint={
                  editing?.hasCredential
                    ? 'Leave empty to keep the stored secret.'
                    : 'Stored in the OS credential vault, never in SQLite.'
                }
              >
                <input
                  className="input"
                  type="password"
                  value={secret}
                  onChange={(event) => setSecret(event.target.value)}
                  placeholder="Paste the API key, token or connection string"
                />
              </Field>
            )}

            {pendingKind && (
              <div className="banner">
                <Icon name="refresh" size={16} />
                <span>
                  Waiting for the provider… complete the sign-in in the window that just opened.
                  KAAL will close it automatically.
                </span>
              </div>
            )}

            <div className="row end">
              <button className="btn" onClick={close}>
                Cancel
              </button>
              {tab === 'signin' && supportsOAuth ? (
                <button
                  className="btn primary"
                  disabled={busy !== null || !clientId.trim() || !clientSecret.trim()}
                  onClick={() => void startOAuth()}
                >
                  {busy === 'oauth' ? 'Opening…' : 'Open sign-in'}
                </button>
              ) : (
                <button
                  className="btn primary"
                  disabled={busy !== null}
                  onClick={() => void connectWithToken()}
                >
                  {busy === 'token' ? 'Verifying…' : 'Connect & verify'}
                </button>
              )}
            </div>
          </div>
        </Modal>
      )}

      {confirmRemove && (
        <ConfirmModal
          title="Remove integration?"
          message={`Remove “${confirmRemove.name}” and delete any stored credentials from the vault?`}
          confirmLabel="Remove"
          danger
          busy={removing}
          onConfirm={removeConfirmed}
          onClose={() => setConfirmRemove(null)}
        />
      )}
    </div>
  );
}

function placeholderFor(key: string): string {
  switch (key) {
    case 'base_url':
      return 'https://api.example.com';
    case 'spreadsheet_id':
      return '1AbCdEf…';
    case 'phone_number_id':
      return '1234567890';
    case 'calendar_id':
      return 'primary';
    default:
      return '';
  }
}

function truncate(value: string): string {
  const clean = value.replace(/\/\/[^@]*@/, '//');
  return clean.length > 22 ? `${clean.slice(0, 21)}…` : clean;
}
