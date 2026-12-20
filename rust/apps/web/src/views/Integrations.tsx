import { useCallback, useEffect, useState } from 'react';
import { api } from '../api';
import type { IntegrationCatalogRow, IntegrationRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Field, Modal, Panel, formatTime } from '../components/ui';
import { Icon } from '../icons';

export function IntegrationsView({ notify, refresh }: ViewProps) {
  const [catalog, setCatalog] = useState<IntegrationCatalogRow[]>([]);
  const [configured, setConfigured] = useState<IntegrationRow[]>([]);
  const [target, setTarget] = useState<IntegrationCatalogRow | null>(null);
  const [settings, setSettings] = useState<Record<string, string>>({});
  const [secret, setSecret] = useState('');
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    const data = await api.get<{
      catalog: IntegrationCatalogRow[];
      configured: IntegrationRow[];
    }>('/integrations');
    setCatalog(data.catalog);
    setConfigured(data.configured);
  }, []);

  useEffect(() => {
    void load().catch((error: Error) => notify(error.message, 'error'));
  }, [load, notify]);

  const connect = async () => {
    if (!target) return;
    setBusy(true);
    try {
      await api.post('/integrations', {
        kind: target.kind,
        name: target.name,
        settings,
        secret: secret.trim() || undefined,
      });
      notify(`${target.name} connected`);
      setTarget(null);
      setSettings({});
      setSecret('');
      await load();
      await refresh();
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setBusy(false);
    }
  };

  const test = async (row: IntegrationRow) => {
    try {
      const result = await api.post<{ detail: string }>(`/integrations/${row.id}/test`);
      notify(result.detail || `${row.name} responded`);
      await load();
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const remove = async (row: IntegrationRow) => {
    try {
      await api.delete(`/integrations/${row.id}`);
      await load();
      await refresh();
      notify(`${row.name} removed`);
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  return (
    <div className="stack">
      <Panel
        title="Connected accounts"
        subtitle="Credentials live in Windows Credential Manager, never in SQLite"
        tight
      >
        {configured.length === 0 ? (
          <Empty title="Nothing connected yet" icon="integrations">
            Pick a service below. KAAL validates the connection with a real API call before it marks
            the account connected.
          </Empty>
        ) : (
          <div className="list">
            {configured.map((row) => (
              <div className="list-row" key={row.id}>
                <Icon name="integrations" size={16} />
                <div className="grow">
                  <div className="list-title">{row.name}</div>
                  <div className="list-meta">
                    {row.kind} · checked {formatTime(row.lastCheckedAt)}
                    {row.lastError ? ` · ${row.lastError}` : ''}
                  </div>
                </div>
                <Badge tone={row.connected ? 'green' : 'red'}>
                  {row.connected ? 'connected' : 'error'}
                </Badge>
                <button className="btn small" onClick={() => void test(row)}>
                  Test
                </button>
                <button className="icon-btn" aria-label="Remove integration" onClick={() => void remove(row)}>
                  <Icon name="trash" size={13} />
                </button>
              </div>
            ))}
          </div>
        )}
      </Panel>

      <Panel title="Catalog" subtitle="Official APIs and documented auth flows" tight>
        <div className="grid cols-3">
          {catalog.map((entry) => (
            <div className="panel tight" key={entry.kind} style={{ background: 'rgba(255,255,255,.02)' }}>
              <div className="panel-head" style={{ marginBottom: 8 }}>
                <div className="panel-title">{entry.name}</div>
                <div className="spacer" />
                <Badge tone="cyan">{entry.auth}</Badge>
              </div>
              <p className="hint" style={{ minHeight: 44 }}>
                {entry.description}
              </p>
              <button
                className="btn small"
                onClick={() => {
                  setTarget(entry);
                  setSettings({});
                  setSecret('');
                }}
              >
                <Icon name="plus" size={13} /> Connect
              </button>
            </div>
          ))}
        </div>
      </Panel>

      {target && (
        <Modal
          title={`Connect ${target.name}`}
          subtitle={`${target.auth} · settings: ${target.settings.join(', ') || 'none'}`}
          onClose={() => setTarget(null)}
        >
          <div className="stack">
            {target.settings.map((key) => (
              <Field key={key} label={key}>
                <input
                  className="input"
                  value={settings[key] ?? ''}
                  onChange={(event) => setSettings({ ...settings, [key]: event.target.value })}
                />
              </Field>
            ))}
            <Field label="Secret / token" hint="Stored in the OS credential vault.">
              <input
                className="input"
                type="password"
                value={secret}
                onChange={(event) => setSecret(event.target.value)}
                placeholder="Paste the API key or token"
              />
            </Field>
            <div className="banner info">
              <Icon name="shield" size={16} />
              <span>
                KAAL calls the provider's own endpoint to verify access. A failed check leaves the
                integration disconnected and reports the provider error.
              </span>
            </div>
            <div className="row end">
              <button className="btn" onClick={() => setTarget(null)}>
                Cancel
              </button>
              <button className="btn primary" disabled={busy} onClick={() => void connect()}>
                {busy ? 'Verifying…' : 'Connect & verify'}
              </button>
            </div>
          </div>
        </Modal>
      )}
    </div>
  );
}
