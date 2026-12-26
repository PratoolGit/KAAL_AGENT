import { useEffect, useState } from 'react';
import { api } from '../api';
import type { ProviderKindRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, ConfirmModal, Empty, Field, Modal, Panel, Toggle } from '../components/ui';
import { Icon } from '../icons';
import { THEME_CONCEPTS } from '../theme';
import { useVoicePlayback, voicePlayer } from '../voice/player';
import {
  detectCapabilities,
  listMicrophones,
  startRecording,
  type VoiceCapabilities,
} from '../voice/speech';

export function SettingsView({
  boot,
  refresh,
  notify,
  navigate,
  openWizard,
  themeConcept,
  setThemeConcept,
  themeMode,
  setThemeMode,
}: ViewProps) {
  const [kinds, setKinds] = useState<ProviderKindRow[]>([]);
  const [adding, setAdding] = useState(false);
  const [form, setForm] = useState({ kind: 'openrouter', name: '', apiKey: '', baseUrl: '' });
  const [confirmRemoveProvider, setConfirmRemoveProvider] = useState<{ id: string; name: string } | null>(null);
  const [removingProvider, setRemovingProvider] = useState(false);
  const [busy, setBusy] = useState(false);
  const [checking, setChecking] = useState(false);
  const [update, setUpdate] = useState<{ version: string; notes?: string } | null>(null);
  const [caps, setCaps] = useState<VoiceCapabilities | null>(null);
  const [localTts, setLocalTts] = useState<{ available: boolean; engine: string | null; detail: string } | null>(null);
  const [openaiVoiceKey, setOpenaiVoiceKey] = useState(false);
  const [mics, setMics] = useState<MediaDeviceInfo[]>([]);
  const [micTest, setMicTest] = useState<'idle' | 'recording' | 'ok'>('idle');
  const [micLevel, setMicLevel] = useState(0);
  const [localModels, setLocalModels] = useState<{ available: boolean; detail: string; modelsDir: string } | null>(null);
  const [dailyBudget, setDailyBudget] = useState(String(boot.settings.dailyBudgetUsd));
  const [budgetError, setBudgetError] = useState<string | null>(null);
  const [maxContext, setMaxContext] = useState(String(boot.settings.maxContextTokens));
  const [contextError, setContextError] = useState<string | null>(null);
  const [localSttBinary, setLocalSttBinary] = useState(boot.settings.voice.localSttBinary ?? '');
  const [section, setSection] = useState<
    'general' | 'appearance' | 'providers' | 'routing' | 'voice' | 'memory' | 'automation' | 'privacy' | 'about'
  >('general');
  const [localSttModel, setLocalSttModel] = useState(boot.settings.voice.localSttModel ?? '');
  const playback = useVoicePlayback();

  useEffect(() => {
    setDailyBudget(String(boot.settings.dailyBudgetUsd));
    setMaxContext(String(boot.settings.maxContextTokens));
    setLocalSttBinary(boot.settings.voice.localSttBinary ?? '');
    setLocalSttModel(boot.settings.voice.localSttModel ?? '');
  }, [
    boot.settings.dailyBudgetUsd,
    boot.settings.maxContextTokens,
    boot.settings.voice.localSttBinary,
    boot.settings.voice.localSttModel,
  ]);

  useEffect(() => {
    void detectCapabilities().then(setCaps);
    void api
      .get<{ local: { available: boolean; detail: string }; modelsDir: string }>('/voice/local')
      .then((data) => setLocalModels({ ...data.local, modelsDir: data.modelsDir }))
      .catch(() => setLocalModels(null));
    void api
      .get<{ localTts?: { available: boolean; engine: string | null; detail: string }; openaiKey?: boolean }>('/voice/status')
      .then((data) => {
        setLocalTts(data.localTts ?? null);
        setOpenaiVoiceKey(Boolean(data.openaiKey));
      })
      .catch(() => {
        setLocalTts(null);
        setOpenaiVoiceKey(false);
      });
  }, []);

  const requestMic = async () => {
    try {
      const recorder = await startRecording(boot.settings.voice.inputDevice);
      setMicTest('recording');
      const timer = window.setInterval(() => setMicLevel(recorder.level()), 90);
      window.setTimeout(async () => {
        window.clearInterval(timer);
        await recorder.stop();
        setMicLevel(0);
        setMicTest('ok');
        setMics(await listMicrophones().catch(() => []));
        notify('Microphone captured audio successfully');
      }, 2200);
    } catch (error) {
      setMicTest('idle');
      notify(`Microphone test failed: ${(error as Error).message}`, 'error');
    }
  };

  const testVoice = async () => {
    const ok = await voicePlayer.speak('KAAL voice check. Your settings sound like this.', {
      id: 'settings-test',
      ttsProvider: boot.settings.voice.ttsProvider,
      voiceURI: boot.settings.voice.ttsVoice,
      rate: boot.settings.voice.speechRate,
      volume: boot.settings.voice.volume,
    });
    if (!ok) {
      notify(
        voicePlayer.getSnapshot().error ?? 'No speech voice is available on this machine.',
        'error',
      );
    }
  };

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

  const removeProviderConfirmed = async () => {
    if (!confirmRemoveProvider) return;
    setRemovingProvider(true);
    try {
      await api.delete(`/providers/${confirmRemoveProvider.id}`);
      setConfirmRemoveProvider(null);
      await refresh();
      notify('Provider removed and its key deleted');
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setRemovingProvider(false);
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

  const navItems: { id: typeof section; label: string; icon: string; group: string }[] = [
    { id: 'general', label: 'General', icon: 'settings', group: 'Workspace' },
    { id: 'appearance', label: 'Appearance', icon: 'sun', group: 'Workspace' },
    { id: 'providers', label: 'AI Models & Providers', icon: 'sparkles', group: 'Workspace' },
    { id: 'routing', label: 'Routing & Sync', icon: 'sliders', group: 'Capabilities' },
    { id: 'voice', label: 'Voice & Speech', icon: 'live', group: 'Capabilities' },
    { id: 'memory', label: 'Memory', icon: 'memory', group: 'Capabilities' },
    { id: 'automation', label: 'Computer Automation', icon: 'automations', group: 'Capabilities' },
    { id: 'privacy', label: 'Privacy & Security', icon: 'shield', group: 'System' },
    { id: 'about', label: 'Updates & About', icon: 'info', group: 'System' },
  ];

  return (
    <div className="settings-shell">
      <nav className="settings-nav" aria-label="Settings sections">
        {navItems.map((item, idx) => {
          const showGroup = idx === 0 || navItems[idx - 1]!.group !== item.group;
          return (
            <div key={item.id}>
              {showGroup && <div className="settings-group-label">{item.group}</div>}
              <button
                type="button"
                className={`settings-nav-item ${section === item.id ? 'active' : ''}`}
                aria-current={section === item.id ? 'true' : undefined}
                onClick={() => setSection(item.id)}
              >
                <Icon name={item.icon} size={14} />
                <span>{item.label}</span>
              </button>
            </div>
          );
        })}
      </nav>
      <div className="stack">
      {section === 'general' && (
        <Panel
          title="General"
          subtitle="Desktop behavior, default assistant mode, and startup preferences"
        >
          <div className="stack" style={{ gap: 16 }}>
            <div className="grid cols-2" style={{ gap: 12 }}>
              <Field label="Default assistant mode" hint="Starting mode for new conversations and Home commands.">
                <select
                  className="select"
                  value={boot.settings.agentMode}
                  onChange={(event) => void saveSettings({ agentMode: event.target.value })}
                >
                  <option value="ask">Ask — conversation only</option>
                  <option value="plan">Plan — structured steps first</option>
                  <option value="execute">Execute — run tools with approvals</option>
                  <option value="autonomous">Autonomous — multi-step delegation</option>
                </select>
              </Field>
              <Field label="Autonomy level" hint="Controls how often KAAL asks before invoking tools.">
                <select
                  className="select"
                  value={String(boot.settings.autonomyLevel)}
                  onChange={(event) => void saveSettings({ autonomyLevel: Number(event.target.value) })}
                >
                  <option value="0">0 · Observe (no tools)</option>
                  <option value="1">1 · Ask (approve each tool)</option>
                  <option value="2">2 · Assist (read-only allowed)</option>
                  <option value="3">3 · Trusted (approved categories)</option>
                </select>
              </Field>
            </div>
            <div className="divider" />
            <div className="stack" style={{ gap: 10 }}>
              <Toggle
                checked={boot.settings.minimizeToTray}
                label="Keep running in system tray when closing the window"
                onChange={(val) => void saveSettings({ minimizeToTray: val })}
              />
              <Toggle
                checked={boot.settings.launchAtStartup}
                disabled={!boot.snapshot.startupSupported}
                label={
                  boot.snapshot.startupSupported
                    ? 'Launch KAAL automatically when signing in'
                    : 'Launch at startup (Windows desktop only)'
                }
                onChange={(val) => void saveSettings({ launchAtStartup: val })}
              />
            </div>
            <div className="divider" />
            <div className="row" style={{ gap: 8, flexWrap: 'wrap' }}>
              <button className="btn small" onClick={() => navigate('integrations')}>
                <Icon name="integrations" size={13} /> Manage integrations
              </button>
              <button className="btn small ghost" onClick={() => openWizard()}>
                <Icon name="sparkles" size={13} /> Re-run setup wizard
              </button>
            </div>
          </div>
        </Panel>
      )}

      {section === 'memory' && (
        <Panel
          title="Memory"
          subtitle="Local long-term facts stored inside SQLite with FTS5 search"
          actions={
            <button className="btn primary small" onClick={() => navigate('memory')}>
              Open Memory Center
            </button>
          }
        >
          <div className="stack" style={{ gap: 14 }}>
            <div className="stat-strip cols-3">
              <div className="stat-strip-item" style={{ cursor: 'default' }}>
                <span className="stat-strip-label">Stored memories</span>
                <span className="stat-strip-value">{boot.snapshot.memories}</span>
              </div>
              <div className="stat-strip-item" style={{ cursor: 'default' }}>
                <span className="stat-strip-label">Conversations</span>
                <span className="stat-strip-value">{boot.snapshot.conversations}</span>
              </div>
              <div className="stat-strip-item" style={{ cursor: 'default' }}>
                <span className="stat-strip-label">Storage</span>
                <span className="stat-strip-value" style={{ fontSize: 13 }}>Local SQLite</span>
              </div>
            </div>
            <div className="banner info">
              <Icon name="shield" size={16} />
              <span>
                Memories never leave your computer unless you enable sync or send relevant context
                to a cloud AI provider you configured. Inspect, edit, export, or delete any entry
                from the Memory Center.
              </span>
            </div>
          </div>
        </Panel>
      )}

      {section === 'automation' && (
        <Panel
          title="Computer Automation"
          subtitle="Background scheduler, desktop control, and tool execution policy"
          actions={
            <button className="btn primary small" onClick={() => navigate('automations')}>
              Open Automations
            </button>
          }
        >
          <div className="stack" style={{ gap: 14 }}>
            <dl className="kv">
              <dt>Scheduler</dt>
              <dd>
                <Badge tone={boot.snapshot.schedulerRunning ? 'green' : 'amber'}>
                  {boot.snapshot.schedulerRunning ? 'running' : 'paused'}
                </Badge>
              </dd>
              <dt>Computer control</dt>
              <dd>
                <Badge tone={boot.capabilities.computer ? 'green' : 'default'}>
                  {boot.capabilities.computer ? 'supported on this OS' : 'unavailable on this OS'}
                </Badge>
              </dd>
              <dt>Registered tools</dt>
              <dd>{boot.snapshot.tools}</dd>
              <dt>Active automations</dt>
              <dd>{boot.snapshot.automations}</dd>
            </dl>
            <div className="row" style={{ gap: 8, flexWrap: 'wrap' }}>
              <button className="btn small" onClick={() => navigate('agents')}>
                <Icon name="agents" size={13} /> Edit tool permissions
              </button>
              <button className="btn small ghost" onClick={() => navigate('tasks')}>
                <Icon name="tasks" size={13} /> View task history
              </button>
            </div>
          </div>
        </Panel>
      )}

      {section === 'privacy' && (
        <Panel
          title="Privacy & Security"
          subtitle="Credential vault protection, audit logs, and telemetry controls"
          actions={
            <button className="btn small" onClick={() => navigate('activity')}>
              <Icon name="activity" size={13} /> Open Security Audit
            </button>
          }
        >
          <div className="stack" style={{ gap: 14 }}>
            <dl className="kv">
              <dt>Credential vault</dt>
              <dd>{boot.snapshot.vault}</dd>
              <dt>Data directory</dt>
              <dd className="mono">{boot.snapshot.dataDir}</dd>
              <dt>OS vault active</dt>
              <dd>
                <Badge tone={boot.capabilities.credentialManager ? 'green' : 'amber'}>
                  {boot.capabilities.credentialManager ? 'native vault' : 'encrypted local fallback'}
                </Badge>
              </dd>
            </dl>
            <div className="divider" />
            <Toggle
              checked={boot.settings.telemetryEnabled}
              label="Allow optional anonymized diagnostics (off by default)"
              onChange={(val) => void saveSettings({ telemetryEnabled: val })}
            />
            <div className="banner info">
              <Icon name="shield" size={16} />
              <span>
                API keys and OAuth tokens are stored inside {boot.snapshot.vault} and never written
                in plaintext into SQLite or sent to the web UI.
              </span>
            </div>
          </div>
        </Panel>
      )}

      {section === 'appearance' && (
      <Panel
        title="Appearance"
        subtitle="Choose your visual direction and color mode — instant across every view"
        actions={
          <div className="segmented">
            <button
              type="button"
              className={`segment ${themeMode === 'dark' ? 'active' : ''}`}
              onClick={() => {
                setThemeMode('dark');
                void saveSettings({ theme: 'dark' });
              }}
            >
              Dark
            </button>
            <button
              type="button"
              className={`segment ${themeMode === 'light' ? 'active' : ''}`}
              onClick={() => {
                setThemeMode('light');
                void saveSettings({ theme: 'light' });
              }}
            >
              Light
            </button>
          </div>
        }
      >
        <div className="grid cols-3" style={{ gap: 12 }}>
          {THEME_CONCEPTS.map((concept) => {
            const bg =
              themeMode === 'light'
                ? '#f8f9fb'
                : concept.id === 'copper'
                  ? '#0c0b09'
                  : '#0b0c10';
            const rail =
              themeMode === 'light'
                ? '#eef0f4'
                : concept.id === 'copper'
                  ? '#14120e'
                  : '#11141c';
            return (
              <button
                key={concept.id}
                type="button"
                className={`card-select ${themeConcept === concept.id ? 'active' : ''}`}
                aria-pressed={themeConcept === concept.id}
                onClick={() => setThemeConcept(concept.id)}
              >
                <div className="theme-preview" style={{ background: bg }} aria-hidden="true">
                  <div className="theme-preview-rail" style={{ background: rail }}>
                    <span className="theme-preview-bar" style={{ width: '80%' }} />
                    <span className="theme-preview-bar" style={{ width: '60%', background: concept.swatch }} />
                    <span className="theme-preview-bar" style={{ width: '70%' }} />
                  </div>
                  <div className="theme-preview-body">
                    <span className="theme-preview-bar" style={{ width: '55%' }} />
                    <span className="theme-preview-accent" style={{ background: concept.swatch }} />
                  </div>
                </div>
                <div className="row between" style={{ marginBottom: 4 }}>
                  <strong style={{ fontSize: 12.5 }}>{concept.name}</strong>
                  <span className="theme-swatch-dot" style={{ background: concept.swatch }} />
                </div>
                <div className="list-meta">{concept.desc}</div>
              </button>
            );
          })}
        </div>
      </Panel>
      )}

      {section === 'providers' && (
      <Panel
        title="AI providers"
        subtitle="Keys are written to the OS credential vault, never to SQLite"
        actions={
          <button type="button" className="btn primary small" onClick={() => setAdding(true)}>
            <Icon name="plus" size={14} /> Add provider
          </button>
        }
        tight
      >
        {boot.providers.length === 0 ? (
          <Empty
            title="No providers configured"
            icon="sparkles"
            action={
              <button type="button" className="btn small" onClick={() => setAdding(true)}>
                <Icon name="plus" size={13} /> Add first provider
              </button>
            }
          >
            Add OpenRouter, OpenAI, Anthropic, Gemini, Groq, NVIDIA NIM or any OpenAI-compatible
            endpoint.
          </Empty>
        ) : (
          <div className="list">
            {boot.providers.map((provider) => (
              <div className="list-row" key={provider.id} style={{ flexWrap: 'wrap' }}>
                <div className="grow" style={{ minWidth: 160 }}>
                  <div className="list-title">{provider.name}</div>
                  <div className="list-meta mono truncate">{provider.baseUrl}</div>
                </div>
                <Badge tone="cyan">{provider.kind}</Badge>
                <Badge tone={provider.models.length ? 'green' : 'amber'}>
                  {provider.models.length} model{provider.models.length === 1 ? '' : 's'}
                </Badge>
                <button type="button" className="btn small" onClick={() => void testProvider(provider.id)}>
                  Test
                </button>
                <button type="button" className="btn small" onClick={() => void discover(provider.id)}>
                  Discover
                </button>
                <button
                  type="button"
                  className="icon-btn"
                  aria-label={`Remove ${provider.name}`}
                  onClick={() => setConfirmRemoveProvider({ id: provider.id, name: provider.name })}
                >
                  <Icon name="trash" size={13} />
                </button>
              </div>
            ))}
          </div>
        )}
      </Panel>
      )}

      {section === 'routing' && (
        <Panel title="Model routing & sync" subtitle="How KAAL picks a model per request and keeps running">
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
              <Field label="Daily budget (USD)" hint="Saved when you leave the field." error={budgetError}>
                <input
                  className="input"
                  type="number"
                  min={0}
                  step={0.5}
                  aria-invalid={Boolean(budgetError)}
                  value={dailyBudget}
                  onChange={(event) => {
                    setDailyBudget(event.target.value);
                    if (budgetError) setBudgetError(null);
                  }}
                  onBlur={() => {
                    const parsed = Number(dailyBudget);
                    if (Number.isNaN(parsed) || parsed < 0) {
                      setBudgetError('Enter a non-negative number (e.g. 0 or 5.00).');
                      return;
                    }
                    setBudgetError(null);
                    if (parsed !== boot.settings.dailyBudgetUsd) {
                      void saveSettings({ dailyBudgetUsd: parsed });
                    }
                  }}
                />
              </Field>
              <Field label="Max context tokens" hint="Minimum 2,000. Saved when you leave the field." error={contextError}>
                <input
                  className="input"
                  type="number"
                  min={2000}
                  step={1000}
                  aria-invalid={Boolean(contextError)}
                  value={maxContext}
                  onChange={(event) => {
                    setMaxContext(event.target.value);
                    if (contextError) setContextError(null);
                  }}
                  onBlur={() => {
                    const parsed = Number(maxContext);
                    if (Number.isNaN(parsed) || parsed < 2000) {
                      setContextError('Must be at least 2,000 tokens.');
                      return;
                    }
                    setContextError(null);
                    if (parsed !== boot.settings.maxContextTokens) {
                      void saveSettings({ maxContextTokens: parsed });
                    }
                  }}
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
      )}

      {section === 'voice' && (
        <Panel
          title="Voice"
          subtitle="Free system & local voices first, cloud providers optional"
          actions={
            <div className="row" style={{ gap: 6 }}>
              {playback.state === 'speaking' || playback.state === 'loading' ? (
                <button className="btn small danger" onClick={() => voicePlayer.stop()}>
                  <Icon name="stop" size={12} /> Stop
                </button>
              ) : null}
              <button className="btn small" onClick={() => void testVoice()}>
                <Icon name="play" size={12} /> Test voice
              </button>
            </div>
          }
        >
          <div className="stack">
            <div className="row" style={{ gap: 8, flexWrap: 'wrap' }}>
              <Badge tone={caps?.synthesis ? 'green' : 'amber'}>
                {caps?.synthesis ? `${caps.voices.length} browser voices` : 'no browser voices'}
              </Badge>
              <Badge tone={localTts?.available ? 'green' : 'default'}>
                {localTts?.available ? `local TTS: ${localTts.engine}` : 'no local backend TTS'}
              </Badge>
              <Badge tone={caps?.recognition ? 'green' : 'default'}>
                {caps?.recognition ? 'webview recognizer' : 'no webview recognizer'}
              </Badge>
              <Badge tone={localModels?.available ? 'green' : 'default'}>
                {localModels?.available ? 'local whisper ready' : 'local whisper not found'}
              </Badge>
            </div>

            <Field label="Speech recognition">
              <select
                className="select"
                value={boot.settings.voice.sttProvider}
                onChange={(event) =>
                  void saveSettings({
                    voice: { ...boot.settings.voice, sttProvider: event.target.value },
                  })
                }
              >
                <option value="browser">Webview recognizer (free, Chrome/Edge only)</option>
                <option value="local-whisper">Local Whisper (free, offline)</option>
                <option value="openai-whisper">OpenAI Whisper (needs a key)</option>
              </select>
            </Field>

            <Field label="Speech synthesis">
              <select
                className="select"
                value={boot.settings.voice.ttsProvider}
                onChange={(event) =>
                  void saveSettings({
                    voice: { ...boot.settings.voice, ttsProvider: event.target.value },
                  })
                }
              >
                <option value="browser">System voices (free, offline)</option>
                <option value="piper">Local backend TTS — Piper / Windows SAPI (free, offline)</option>
                <option value="openai-tts">OpenAI TTS (needs a key)</option>
              </select>
            </Field>

            <Field label="Voice">
              <select
                className="select"
                value={boot.settings.voice.ttsVoice ?? ''}
                onChange={(event) =>
                  void saveSettings({
                    voice: { ...boot.settings.voice, ttsVoice: event.target.value || null },
                  })
                }
                disabled={!caps?.synthesis && !localTts?.available && !openaiVoiceKey}
              >
                <option value="">
                  {caps?.synthesis
                    ? 'System default'
                    : localTts?.available
                      ? `Local default (${localTts.engine})`
                      : openaiVoiceKey
                        ? 'OpenAI default (alloy)'
                        : 'No voices detected'}
                </option>
                {(caps?.voices ?? []).map((voice) => (
                  <option key={voice.voiceURI} value={voice.voiceURI}>
                    {voice.name} · {voice.localService ? 'offline' : 'online'} · {voice.lang}
                  </option>
                ))}
              </select>
            </Field>

            <div className="row" style={{ gap: 14 }}>
              <label className="field grow">
                <span>Speed · {boot.settings.voice.speechRate.toFixed(2)}×</span>
                <input
                  className="slider"
                  type="range"
                  min={0.5}
                  max={2}
                  step={0.05}
                  value={boot.settings.voice.speechRate}
                  onChange={(event) =>
                    void saveSettings({
                      voice: {
                        ...boot.settings.voice,
                        speechRate: Number(event.target.value),
                      },
                    })
                  }
                />
              </label>
              <label className="field grow">
                <span>Volume · {Math.round(boot.settings.voice.volume * 100)}%</span>
                <input
                  className="slider"
                  type="range"
                  min={0}
                  max={1}
                  step={0.05}
                  value={boot.settings.voice.volume}
                  onChange={(event) =>
                    void saveSettings({
                      voice: { ...boot.settings.voice, volume: Number(event.target.value) },
                    })
                  }
                />
              </label>
            </div>

            <div className="row" style={{ gap: 18 }}>
              <Toggle
                checked={boot.settings.voice.autoSpeak}
                onChange={(value) =>
                  void saveSettings({ voice: { ...boot.settings.voice, autoSpeak: value } })
                }
                label="Speak chat replies"
              />
              <Toggle
                checked={boot.settings.voice.handsFree}
                onChange={(value) =>
                  void saveSettings({ voice: { ...boot.settings.voice, handsFree: value } })
                }
                label="Live Talk hands-free"
              />
              <Toggle
                checked={boot.settings.voice.bargeIn}
                onChange={(value) =>
                  void saveSettings({ voice: { ...boot.settings.voice, bargeIn: value } })
                }
                label="Barge-in"
              />
            </div>

            <Field
              label="Microphone"
              hint="Used for Live Talk and dictation. Live Talk also falls back to the system default."
            >
              <div className="row">
                <select
                  className="select grow"
                  value={boot.settings.voice.inputDevice ?? ''}
                  onChange={(event) =>
                    void saveSettings({
                      voice: { ...boot.settings.voice, inputDevice: event.target.value || null },
                    })
                  }
                >
                  <option value="">System default</option>
                  {mics.map((device, index) => (
                    <option key={device.deviceId || index} value={device.deviceId}>
                      {device.label || `Input ${index + 1}`}
                    </option>
                  ))}
                </select>
                <button className="btn small" onClick={() => void requestMic()}>
                  {micTest === 'recording' ? 'Listening…' : micTest === 'ok' ? 'Test again' : 'Test mic'}
                </button>
              </div>
            </Field>
            {micTest === 'recording' && (
              <div className="progress">
                <div
                  className="progress-bar"
                  style={{ width: `${Math.min(100, Math.round(micLevel * 320))}%` }}
                />
              </div>
            )}

            <div className="divider" />

            <Field
              label="Local Whisper binary"
              hint="Optional. Point at whisper-cli.exe; empty means auto-detect on PATH. Saved on blur."
            >
              <input
                className="input mono"
                placeholder="C:\Tools\whisper\whisper-cli.exe"
                value={localSttBinary}
                onChange={(event) => setLocalSttBinary(event.target.value)}
                onBlur={() => {
                  const next = localSttBinary.trim() || null;
                  if (next !== boot.settings.voice.localSttBinary) {
                    void saveSettings({
                      voice: { ...boot.settings.voice, localSttBinary: next },
                    });
                  }
                }}
              />
            </Field>
            <Field
              label="Local Whisper model"
              hint={
                localModels
                  ? `ggml model file. Models folder: ${localModels.modelsDir}. Saved on blur.`
                  : 'ggml model file, for example ggml-base.en.bin. Saved on blur.'
              }
            >
              <input
                className="input mono"
                placeholder="C:\Models\ggml-base.en.bin"
                value={localSttModel}
                onChange={(event) => setLocalSttModel(event.target.value)}
                onBlur={() => {
                  const next = localSttModel.trim() || null;
                  if (next !== boot.settings.voice.localSttModel) {
                    void saveSettings({
                      voice: { ...boot.settings.voice, localSttModel: next },
                    });
                  }
                }}
              />
            </Field>
            {localModels && (
              <div className={`banner ${localModels.available ? 'info' : ''}`}>
                <Icon name="info" size={16} />
                <span>{localModels.detail}</span>
              </div>
            )}

            <span className="hint">
              Recognition audio is only sent to a provider when you use that provider. The Windows
              voices and any local model work with no account and no network.
            </span>
          </div>
        </Panel>
      )}

      {section === 'about' && (
      <div className="stack">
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
              onClick={() => openWizard()}
            >
              Re-run setup wizard
            </button>
          </div>
        </Panel>
      </div>
      )}
      </div>

      {adding && (
        <Modal
          title="Add AI provider"
          subtitle="Catalog models are seeded automatically; discovery refreshes them"
          onClose={() => setAdding(false)}
        >
          <form
            className="stack"
            onSubmit={(event) => {
              event.preventDefault();
              if (selectedKind?.requiresKey && !form.apiKey.trim()) return;
              void addProvider();
            }}
          >
            <Field label="Provider">
              <select
                className="select"
                data-autofocus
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
              error={
                selectedKind?.requiresKey && form.apiKey.length > 0 && !form.apiKey.trim()
                  ? 'API key cannot be blank.'
                  : null
              }
            >
              <input
                className="input"
                type="password"
                autoComplete="off"
                aria-invalid={Boolean(selectedKind?.requiresKey && form.apiKey.length > 0 && !form.apiKey.trim())}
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
              <button type="button" className="btn" onClick={() => setAdding(false)}>
                Cancel
              </button>
              <button
                type="submit"
                className="btn primary"
                disabled={busy || Boolean(selectedKind?.requiresKey && !form.apiKey.trim())}
              >
                {busy ? 'Saving…' : 'Add provider'}
              </button>
            </div>
          </form>
        </Modal>
      )}

      {confirmRemoveProvider && (
        <ConfirmModal
          title="Remove AI provider?"
          message={`Remove “${confirmRemoveProvider.name}” and delete its stored API key from the credential vault?`}
          confirmLabel="Remove"
          danger
          busy={removingProvider}
          onConfirm={removeProviderConfirmed}
          onClose={() => setConfirmRemoveProvider(null)}
        />
      )}
    </div>
  );
}
