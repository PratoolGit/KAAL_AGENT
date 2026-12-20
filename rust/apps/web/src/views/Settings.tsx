import { useEffect, useState } from 'react';
import { api } from '../api';
import type { ProviderKindRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Field, Modal, Panel, Toggle } from '../components/ui';
import { Icon } from '../icons';

export function SettingsView({ boot, refresh, notify }: ViewProps) {
  const [kinds, setKinds] = useState<ProviderKindRow[]>([]);
  const [adding, setAdding] = useState(false);
  const [form, setForm] = useState({ kind: 'openrouter', name: '', apiKey: '', baseUrl: '' });
  const [busy, setBusy] = useState(false);
  const [checking, setChecking] = useState(false);
  const [update, setUpdate] = useState<{ version: string; notes?: string } | null>(null);

  useEffect(() => {
    void api
      .get<{ kinds: ProviderKindRow[] }>('/providers')
      .then((data) => setKinds(data.kinds))
      .catch(() => setKinds([]));
  }, []);

  const saveSettings = async (patch: Record<string, unknown>) => {
    try {
      await api.patch('/settings', patch);
      await refresh();
      notify('Settings saved');
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const addProvider = async () => {
    setBusy(true);
    try {
      const result = await api.post<{ seededModels: number }>('/providers', {
        kind: form.kind,
        name: form.name || undefined,
        apiKey: form.apiKey || undefined,
        baseUrl: form.baseUrl || undefined,
      });
      notify(`Provider added with ${result.seededModels} models`);
      setAdding(false);
      setForm({ kind: 'openrouter', name: '', apiKey: '', baseUrl: '' });
      await refresh();
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setBusy(false);
    }
  };

  const testProvider = async (id: string) => {
    try {
      const result = await api.post<{ ok: boolean; detail: string; latencyMs: number }>(
        `/providers/${id}/test`,
      );
      notify(result.ok ? `Healthy (${result.latencyMs} ms)` : result.detail, result.ok ? 'success' : 'error');
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const discover = async (id: string) => {
    try {
      const result = await api.post<{ discovered: number }>(`/providers/${id}/discover`);
      notify(`${result.discovered} models discovered`);
      await refresh();
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const removeProvider = async (id: string) => {
    try {
      await api.delete(`/providers/${id}`);
      await refresh();
      notify('Provider removed and its key deleted');
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const checkUpdates = async () => {
    setChecking(true);
    try {
      const result = await api.post<{ update: { version: string; notes?: string } | null; detail?: string }>(
        '/updates/check',
      );
      setUpdate(result.update);
      notify(result.update ? `Update ${result.update.version} available` : result.detail ?? 'Up to date');
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setChecking(false);
    }
  };

  const syncNow = async () => {
    try {
      const result = await api.post<{ push: { pushed: number }; pull: { applied: number } }>('/sync/now');
      notify(`Pushed ${result.push.pushed}, applied ${result.pull.applied}`);
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const selectedKind = kinds.find((kind) => kind.id === form.kind);

  return (
    <div className="stack">
      <Panel
        title="AI providers"
        subtitle="Keys are written to the OS credential vault, never to SQLite"
        actions={
          <button className="btn primary small" onClick={() => setAdding(true)}>
            <Icon name="plus" size={14} /> Add provider
          </button>
        }
        tight
      >
        {boot.providers.length === 0 ? (
          <Empty title="No providers configured" icon="sparkles">
            Add OpenRouter, OpenAI, Anthropic, Gemini, Groq, NVIDIA NIM or any OpenAI-compatible
            endpoint.
          </Empty>
        ) : (
          <div className="list">
            {boot.providers.map((provider) => (
              <div className="stack" key={provider.id} style={{ gap: 6 }}>
                <div className="list-row">
                  <div className="grow">
                    <div className="list-title">{provider.name}</div>
                    <div className="list-meta mono">{provider.baseUrl}</div>
                  </div>
                  <Badge tone="cyan">{provider.kind}</Badge>
                  <Badge tone={provider.models.length ? 'green' : 'amber'}>
                    {provider.models.length} models
                  </Badge>
                  <button className="btn small" onClick={() => void testProvider(provider.id)}>
                    Test
                  </button>
                  <button className="btn small" onClick={() => void discover(provider.id)}>
                    Discover
                  </button>
                  <button
                    className="icon-btn"
                    aria-label="Remove provider"
                    onClick={() => void removeProvider(provider.id)}
                  >
                    <Icon name="trash" size={13} />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </Panel>

      <div className="grid cols-2">
        <Panel title="Model routing" subtitle="How KAAL picks a model per request">
          <div className="stack">
            <Field label="Routing mode">
              <select
                className="select"
                value={boot.settings.routingMode}
                onChange={(event) => void saveSettings({ routingMode: event.target.value })}
              >
                <option value="automatic">Automatic (capability + cost)</option>
                <option value="manual">Manual (default model)</option>
                <option value="cheapest">Cheapest capable</option>
                <option value="fastest">Fastest capable</option>
                <option value="best">Best quality</option>
              </select>
            </Field>
            <Field label="Default model">
              <select
                className="select"
                value={boot.settings.defaultModel ?? ''}
                onChange={(event) =>
                  void saveSettings({ defaultModel: event.target.value || null })
                }
              >
                <option value="">Auto route</option>
                {boot.models.map((model) => (
                  <option key={`${model.providerId}-${model.id}`} value={model.id}>
                    {model.displayName}
                  </option>
                ))}
              </select>
            </Field>
            <div className="grid cols-2">
              <Field label="Daily budget (USD)">
                <input
                  className="input"
                  type="number"
                  min={0}
                  step={0.5}
                  value={boot.settings.dailyBudgetUsd}
                  onChange={(event) =>
                    void saveSettings({ dailyBudgetUsd: Number(event.target.value) })
                  }
                />
              </Field>
              <Field label="Max context tokens">
                <input
                  className="input"
                  type="number"
                  min={2000}
                  step={1000}
                  value={boot.settings.maxContextTokens}
                  onChange={(event) =>
                    void saveSettings({ maxContextTokens: Number(event.target.value) })
                  }
                />
              </Field>
            </div>
            <div className="row">
              <Toggle
                checked={boot.settings.syncEnabled}
                onChange={(value) => void saveSettings({ syncEnabled: value })}
                label="Cloud sync (folder provider)"
              />
              <button className="btn small" onClick={() => void syncNow()}>
                <Icon name="refresh" size={13} /> Sync now
              </button>
            </div>
            <div className="row">
              <Toggle
                checked={boot.settings.launchAtStartup}
                onChange={(value) => void saveSettings({ launchAtStartup: value })}
                label={
                  boot.snapshot.startupSupported
                    ? 'Launch at Windows startup'
                    : 'Launch at startup (Windows only)'
                }
                disabled={!boot.snapshot.startupSupported}
              />
              <Toggle
                checked={boot.settings.minimizeToTray}
                onChange={(value) => void saveSettings({ minimizeToTray: value })}
                label="Keep running in tray"
              />
            </div>
          </div>
        </Panel>

        <Panel title="Voice" subtitle="Speech recognition and synthesis">
          <div className="stack">
            <Field label="Speech-to-text provider">
              <select
                className="select"
                value={boot.settings.voice.sttProvider}
                onChange={(event) =>
                  void saveSettings({ voice: { ...boot.settings.voice, sttProvider: event.target.value } })
                }
              >
                <option value="openai">OpenAI Whisper</option>
                <option value="none">Disabled</option>
              </select>
            </Field>
            <Field label="Text-to-speech provider">
              <select
                className="select"
                value={boot.settings.voice.ttsProvider}
                onChange={(event) =>
                  void saveSettings({ voice: { ...boot.settings.voice, ttsProvider: event.target.value } })
                }
              >
                <option value="openai">OpenAI TTS</option>
                <option value="none">Disabled</option>
              </select>
            </Field>
            <Field label="Voice">
              <input
                className="input"
                placeholder="alloy"
                value={boot.settings.voice.ttsVoice ?? ''}
                onChange={(event) =>
                  void saveSettings({
                    voice: { ...boot.settings.voice, ttsVoice: event.target.value || null },
                  })
                }
              />
            </Field>
            <div className="row">
              <Toggle
                checked={boot.settings.voice.handsFree}
                onChange={(value) =>
                  void saveSettings({ voice: { ...boot.settings.voice, handsFree: value } })
                }
                label="Hands-free"
              />
              <Toggle
                checked={boot.settings.voice.bargeIn}
                onChange={(value) =>
                  void saveSettings({ voice: { ...boot.settings.voice, bargeIn: value } })
                }
                label="Barge-in"
              />
            </div>
            <span className="hint">
              Microphone and speaker selection uses the Windows default devices; speech is streamed
              to your chosen provider only when you talk.
            </span>
          </div>
        </Panel>
      </div>

      <div className="grid cols-2">
        <Panel title="Updates" subtitle="Signed manifests, verified with Ed25519">
          <div className="stack">
            <div className="row">
              <button className="btn" disabled={checking} onClick={() => void checkUpdates()}>
                <Icon name="upload" size={14} /> {checking ? 'Checking…' : 'Check for updates'}
              </button>
              <span className="hint">Version {boot.snapshot.version}</span>
            </div>
            {update && (
              <div className="banner info">
                <Icon name="upload" size={16} />
                <span>
                  {update.version} is available. Installers are downloaded from the release page and
                  verified before installation.
                </span>
              </div>
            )}
            <span className="hint">
              Set the update endpoint and public key in app_settings (update.endpoint,
              update.publicKey) or KAAL_UPDATE_ENDPOINT / KAAL_UPDATE_PUBKEY.
            </span>
          </div>
        </Panel>

        <Panel title="About" subtitle="Local-first by design">
          <dl className="kv">
            <dt>Version</dt>
            <dd>{boot.snapshot.version}</dd>
            <dt>Platform</dt>
            <dd>{boot.snapshot.platform}</dd>
            <dt>Data folder</dt>
            <dd className="mono">{boot.snapshot.dataDir}</dd>
            <dt>Credential vault</dt>
            <dd>{boot.snapshot.vault}</dd>
            <dt>Tools</dt>
            <dd>{boot.snapshot.tools}</dd>
            <dt>Scheduler</dt>
            <dd>{boot.snapshot.schedulerRunning ? 'running' : 'stopped'}</dd>
          </dl>
          <div className="row" style={{ marginTop: 12 }}>
            <button
              className="btn small"
              onClick={() => void saveSettings({ onboardingComplete: false })}
            >
              Re-run setup wizard
            </button>
          </div>
        </Panel>
      </div>

      {adding && (
        <Modal
          title="Add AI provider"
          subtitle="Catalog models are seeded automatically; discovery refreshes them"
          onClose={() => setAdding(false)}
        >
          <div className="stack">
            <Field label="Provider">
              <select
                className="select"
                value={form.kind}
                onChange={(event) => setForm({ ...form, kind: event.target.value })}
              >
                {kinds.map((kind) => (
                  <option key={kind.id} value={kind.id}>
                    {kind.name}
                  </option>
                ))}
              </select>
            </Field>
            <Field label="Display name (optional)">
              <input
                className="input"
                value={form.name}
                onChange={(event) => setForm({ ...form, name: event.target.value })}
              />
            </Field>
            <Field
              label="API key"
              hint={selectedKind?.requiresKey ? 'Required for this provider.' : 'Optional for local endpoints.'}
            >
              <input
                className="input"
                type="password"
                value={form.apiKey}
                onChange={(event) => setForm({ ...form, apiKey: event.target.value })}
              />
            </Field>
            <Field
              label="Base URL (optional)"
              hint={selectedKind ? `Default: ${selectedKind.defaultBaseUrl}` : undefined}
            >
              <input
                className="input mono"
                value={form.baseUrl}
                onChange={(event) => setForm({ ...form, baseUrl: event.target.value })}
              />
            </Field>
            <div className="row end">
              <button className="btn" onClick={() => setAdding(false)}>
                Cancel
              </button>
              <button className="btn primary" disabled={busy} onClick={() => void addProvider()}>
                {busy ? 'Saving…' : 'Add provider'}
              </button>
            </div>
          </div>
        </Modal>
      )}
    </div>
  );
}
