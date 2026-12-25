import { useCallback, useEffect, useState } from 'react';
import { api } from '../api';
import type {
  GoogleAccountRow,
  GoogleDisconnectRow,
  GoogleFlowRow,
  GoogleServiceRow,
} from '../types';
import type { ViewProps } from '../App';
import { Badge, Field, Panel, formatTime } from '../components/ui';
import { Icon } from '../icons';

const STATUS_LABEL: Record<string, string> = {
  connected: 'Connected',
  expired: 'Needs re-auth',
  error: 'Error',
  disconnected: 'Not connected',
  authorized: 'Authorized',
  not_authorized: 'Not authorized',
  disabled: 'Disabled',
};

const STATUS_TONE: Record<string, 'green' | 'amber' | 'red' | 'default' | 'cyan'> = {
  connected: 'green',
  authorized: 'cyan',
  expired: 'amber',
  error: 'red',
  disabled: 'default',
  disconnected: 'default',
  not_authorized: 'default',
};

const CLIENT_SOURCE: Record<string, string> = {
  saved: 'saved on this machine',
  environment: 'KAAL_GOOGLE_CLIENT_ID',
  file: 'config/google-oauth.json',
};

/**
 * Connected Google account: sign-in, identity, granted permissions and the
 * per-service authorization the agent tools depend on.
 */
export function GoogleAccountView({ notify, refresh }: Pick<ViewProps, 'notify' | 'refresh'>) {
  const [account, setAccount] = useState<GoogleAccountRow | null>(null);
  const [flow, setFlow] = useState<GoogleFlowRow | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [editingClient, setEditingClient] = useState(false);
  const [clientId, setClientId] = useState('');
  const [clientSecret, setClientSecret] = useState('');

  const load = useCallback(async () => {
    const data = await api.get<GoogleAccountRow>('/google/account');
    setAccount(data);
  }, []);

  useEffect(() => {
    void load().catch((error: Error) => setFailure(error.message));
  }, [load]);

  // While the browser holds the consent page, watch the flow on this side.
  useEffect(() => {
    if (!flow || flow.status !== 'pending') return;
    const timer = window.setInterval(() => {
      void api
        .get<GoogleFlowRow>(`/google/flows/${flow.id}`)
        .then(async (state) => {
          if (state.status === 'pending') return;
          setFlow(state);
          await load();
          if (state.status === 'succeeded') {
            notify(`Google account ${state.email ?? ''} connected`.replace('  ', ' '));
            await refresh();
          } else {
            notify(state.error ?? 'Google sign-in did not complete', 'error');
          }
        })
        .catch((error: Error) => setFailure(error.message));
    }, 900);
    return () => window.clearInterval(timer);
  }, [flow, load, notify, refresh]);

  const startConnect = async (services: string[]) => {
    setBusy('connect');
    setFailure(null);
    try {
      const started = await api.post<GoogleFlowRow>('/google/connect', { services });
      setFlow(started);
    } catch (error) {
      setFailure((error as Error).message);
    } finally {
      setBusy(null);
    }
  };

  const authorizeService = async (service: GoogleServiceRow) => {
    setBusy(service.kind);
    setFailure(null);
    try {
      const started = await api.post<GoogleFlowRow>(`/google/services/${service.kind}/authorize`);
      setFlow(started);
    } catch (error) {
      setFailure((error as Error).message);
    } finally {
      setBusy(null);
    }
  };

  const cancelFlow = async () => {
    if (!flow) return;
    try {
      const cancelled = await api.post<GoogleFlowRow>(`/google/flows/${flow.id}/cancel`);
      setFlow(cancelled);
      notify('Sign-in cancelled');
    } catch (error) {
      setFailure((error as Error).message);
    }
  };

  const verify = async () => {
    setBusy('verify');
    try {
      await api.post('/google/refresh');
      await load();
      await refresh();
      notify('Google account verified with a live API call');
    } catch (error) {
      setFailure((error as Error).message);
      await load();
    } finally {
      setBusy(null);
    }
  };

  const disconnect = async () => {
    if (!window.confirm('Disconnect Google? KAAL revokes its access at Google and deletes the stored tokens.')) {
      return;
    }
    setBusy('disconnect');
    try {
      const report = await api.post<GoogleDisconnectRow>('/google/disconnect');
      setFlow(null);
      await load();
      await refresh();
      if (report.revoked) {
        notify('Google disconnected — the grant was revoked at Google');
      } else {
        notify(
          `Google disconnected locally, but Google did not confirm the revocation${
            report.revokeError ? `: ${report.revokeError}` : ''
          }`,
          'error',
        );
      }
    } catch (error) {
      setFailure((error as Error).message);
    } finally {
      setBusy(null);
    }
  };

  const saveClient = async () => {
    setBusy('client');
    setFailure(null);
    try {
      await api.post('/google/client', {
        clientId: clientId.trim(),
        clientSecret: clientSecret.trim() ? clientSecret.trim() : undefined,
      });
      setClientSecret('');
      setEditingClient(false);
      await load();
      notify('Google OAuth client saved on this machine');
    } catch (error) {
      setFailure((error as Error).message);
    } finally {
      setBusy(null);
    }
  };

  if (!account) {
    return (
      <Panel title="Google account" subtitle="Sign in with your browser" tight>
        <div className="stack" style={{ padding: 16 }}>
          <div className="banner">
            <Icon name="refresh" size={16} />
            <span>{failure ?? 'Loading the Google connection…'}</span>
          </div>
        </div>
      </Panel>
    );
  }

  const configured = account.configured;
  const connected = account.connected;

  return (
    <Panel
      title="Google account"
      subtitle={
        connected
          ? `${account.email ?? 'Signed in'} · tokens stay in the OS credential vault`
          : 'Sign in with your default browser — OAuth 2.0 + PKCE'
      }
      actions={
        <span className={`status-pill badge ${STATUS_TONE[account.status] ?? ''}`}>
          <span className={`dot ${connected ? '' : account.status === 'expired' ? 'warn' : 'off'}`} />
          {STATUS_LABEL[account.status] ?? account.status}
        </span>
      }
      tight
    >
      <div className="stack" style={{ padding: 16 }}>
        {failure && (
          <div className="banner" style={{ fontSize: 12 }}>
            <Icon name="x" size={14} />
            <span>{failure}</span>
          </div>
        )}

        {!configured && (
          <>
            <div className="banner info">
              <Icon name="shield" size={16} />
              <span>
                One-click Google sign-in requires a KAAL-managed OAuth app on the backend. This
                self-hosted/unsigned build does not ship preconfigured Google credentials yet.
              </span>
            </div>
            <details open={editingClient} onToggle={(event) => setEditingClient(event.currentTarget.open)}>
              <summary className="small muted" style={{ cursor: 'pointer', fontWeight: 500 }}>
                Advanced: Self-hosted / Developer OAuth client
              </summary>
              <div className="stack" style={{ gap: 12, marginTop: 10 }}>
                <ol className="hint" style={{ paddingLeft: 16, margin: 0 }}>
                  <li>Google Cloud Console → APIs &amp; Services → enable Gmail, Drive, Calendar or Sheets.</li>
                  <li>OAuth consent screen → add yourself as a test user (or publish the app).</li>
                  <li>Credentials → Create credentials → OAuth client ID → type “Desktop app”.</li>
                  <li>Paste the client id below. Redirects stay on 127.0.0.1 with an ephemeral port.</li>
                </ol>
                <div className="grid cols-2" style={{ gap: 10 }}>
                  <Field label="OAuth client id" hint={account.clientId ? `Using ${account.clientId}` : undefined}>
                    <input
                      className="input"
                      value={clientId}
                      placeholder="000000-abc.apps.googleusercontent.com"
                      onChange={(event) => setClientId(event.target.value)}
                    />
                  </Field>
                  <Field
                    label="Client secret (optional)"
                    hint={account.hasClientSecret ? 'A secret is already stored in the vault.' : 'Only for “Web application” clients.'}
                  >
                    <input
                      className="input"
                      type="password"
                      value={clientSecret}
                      onChange={(event) => setClientSecret(event.target.value)}
                    />
                  </Field>
                  <div className="row" style={{ gap: 6 }}>
                    <button
                      className="btn primary small"
                      disabled={busy === 'client' || !clientId.trim()}
                      onClick={() => void saveClient()}
                    >
                      {busy === 'client' ? 'Saving…' : 'Save client'}
                    </button>
                    {account.clientSource && (
                      <span className="small dim">
                        Source: {CLIENT_SOURCE[account.clientSource] ?? account.clientSource}
                      </span>
                    )}
                  </div>
                </div>
              </div>
            </details>
          </>
        )}

        {configured && editingClient && (
          <div className="grid cols-2" style={{ gap: 10 }}>
            <Field label="OAuth client id" hint={account.clientId ? `Using ${account.clientId}` : undefined}>
              <input
                className="input"
                value={clientId}
                placeholder="000000-abc.apps.googleusercontent.com"
                onChange={(event) => setClientId(event.target.value)}
              />
            </Field>
            <Field
              label="Client secret (optional)"
              hint={account.hasClientSecret ? 'A secret is already stored in the vault.' : 'Only for “Web application” clients.'}
            >
              <input
                className="input"
                type="password"
                value={clientSecret}
                onChange={(event) => setClientSecret(event.target.value)}
              />
            </Field>
            <div className="row" style={{ gap: 6 }}>
              <button
                className="btn primary small"
                disabled={busy === 'client' || !clientId.trim()}
                onClick={() => void saveClient()}
              >
                {busy === 'client' ? 'Saving…' : 'Save client'}
              </button>
              {account.clientSource && (
                <span className="small dim">
                  Source: {CLIENT_SOURCE[account.clientSource] ?? account.clientSource}
                </span>
              )}
            </div>
          </div>
        )}

        {configured && !connected && (
          <div className="row" style={{ gap: 8 }}>
            <button
              className="btn primary"
              disabled={busy !== null || flow?.status === 'pending'}
              onClick={() => void startConnect([])}
            >
              <Icon name="plus" size={13} /> Connect Google
            </button>
            <span className="small muted">
              KAAL asks only for your name, email and picture. Gmail, Drive and Calendar are added
              later, one permission at a time.
            </span>
          </div>
        )}

        {connected && (
          <>
            <div className="integration-card connected">
              <div className="integration-head">
                <div className="icon-tile">
                  <Icon name="check" size={15} />
                </div>
                <div className="grow">
                  <div className="list-title">{account.email}</div>
                  <div className="list-meta">
                    {account.name ?? 'Google account'} · connected {formatTime(account.connectedAt)} ·
                    checked {formatTime(account.checkedAt)}
                  </div>
                </div>
                <Badge tone={STATUS_TONE[account.status] ?? 'default'}>
                  {STATUS_LABEL[account.status] ?? account.status}
                </Badge>
              </div>
              {account.lastError && (
                <div className="banner" style={{ fontSize: 11 }}>
                  <Icon name="x" size={13} />
                  <span>{account.lastError}</span>
                </div>
              )}
              <div className="row" style={{ gap: 6 }}>
                <button className="btn small" disabled={busy !== null} onClick={() => void verify()}>
                  {busy === 'verify' ? 'Verifying…' : 'Verify now'}
                </button>
                <button
                  className="btn small"
                  disabled={busy !== null || flow?.status === 'pending'}
                  onClick={() => void startConnect([])}
                >
                  Reconnect
                </button>
                <button className="btn small ghost" disabled={busy !== null} onClick={() => void disconnect()}>
                  {busy === 'disconnect' ? 'Disconnecting…' : 'Disconnect'}
                </button>
                <div className="grow" />
                <a
                  className="btn small ghost"
                  href={account.permissionsUrl}
                  target="_blank"
                  rel="noreferrer noopener"
                >
                  Manage at Google
                </a>
              </div>
            </div>

            <div className="stack" style={{ gap: 6 }}>
              <div className="small muted">Granted permissions</div>
              <div className="row" style={{ gap: 5, flexWrap: 'wrap' }}>
                {account.permissions.map((permission) => (
                  <span
                    key={permission.scope}
                    className="chip"
                    style={{ opacity: permission.granted ? 1 : 0.55 }}
                    title={permission.scope}
                  >
                    {permission.granted ? '✓' : '·'} {permission.label}
                  </span>
                ))}
              </div>
            </div>

            <div className="grid cols-2 stagger">
              {account.services.map((service) => (
                <article
                  key={service.kind}
                  className={`integration-card ${service.connected ? 'connected' : ''}`}
                >
                  <div className="integration-head">
                    <div className="icon-tile">
                      <Icon name={service.connected ? 'check' : 'integrations'} size={15} />
                    </div>
                    <div className="grow">
                      <div className="list-title">{service.name}</div>
                      <div className="list-meta">{service.description}</div>
                    </div>
                    <span className={`status-pill badge ${STATUS_TONE[service.status] ?? ''}`}>
                      <span className={`dot ${service.connected ? '' : 'off'}`} />
                      {STATUS_LABEL[service.status] ?? service.status}
                    </span>
                  </div>
                  {service.lastError && (
                    <div className="banner" style={{ fontSize: 11 }}>
                      <Icon name="x" size={13} />
                      <span>{service.lastError}</span>
                    </div>
                  )}
                  <div className="row" style={{ gap: 5 }}>
                    <span className="chip">{service.actions.length} agent actions</span>
                    {service.authorized && <span className="chip">permission granted</span>}
                  </div>
                  <div className="row" style={{ gap: 6 }}>
                    <button
                      className="btn small"
                      disabled={busy !== null || flow?.status === 'pending'}
                      onClick={() => void authorizeService(service)}
                    >
                      {busy === service.kind
                        ? 'Opening…'
                        : service.authorized
                          ? 'Re-authorize'
                          : 'Authorize'}
                    </button>
                    <span className="small dim">
                      {service.authorized
                        ? 'Requesting it again only refreshes the granted scope.'
                        : 'Requests this permission in your browser.'}
                    </span>
                  </div>
                </article>
              ))}
            </div>
          </>
        )}

        {flow?.status === 'pending' && (
          <div className="banner info">
            <Icon name="refresh" size={16} />
            <span>
              Waiting for your browser to finish “{flow.purpose}”.{' '}
              <a href={flow.authUrl} target="_blank" rel="noreferrer noopener">
                Open the sign-in page
              </a>{' '}
              if it did not open.{' '}
              <button className="btn small ghost" onClick={() => void cancelFlow()}>
                Cancel
              </button>
            </span>
          </div>
        )}

        {flow?.openError && flow.status === 'pending' && (
          <div className="banner" style={{ fontSize: 12 }}>
            <Icon name="x" size={14} />
            <span>{flow.openError}</span>
          </div>
        )}

        {flow && flow.status !== 'pending' && (
          <div className="banner" style={{ fontSize: 12 }}>
            <Icon name={flow.status === 'succeeded' ? 'check' : 'x'} size={14} />
            <span>
              {flow.status === 'succeeded'
                ? `${flow.purpose} completed${flow.email ? ` for ${flow.email}` : ''}.`
                : (flow.error ?? `Sign-in ${flow.status.replace('_', ' ')}.`)}
            </span>
          </div>
        )}

        {configured && (
          <div className="row" style={{ gap: 6 }}>
            <div className="grow" />
            <button className="btn small ghost" onClick={() => setEditingClient((open) => !open)}>
              {editingClient ? 'Hide client settings' : 'Change OAuth client'}
            </button>
          </div>
        )}
      </div>
    </Panel>
  );
}
