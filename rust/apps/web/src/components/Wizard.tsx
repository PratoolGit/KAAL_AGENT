import { useState } from 'react';
import { api } from '../api';
import type { Bootstrap } from '../types';
import { Badge, Field, Modal } from './ui';
import { Icon } from '../icons';

export function Wizard({
  boot,
  onClose,
  onDone,
  notify,
}: {
  boot: Bootstrap;
  onClose: () => void;
  onDone: () => Promise<void>;
  notify: (message: string, tone?: 'success' | 'error') => void;
}) {
  const [step, setStep] = useState(boot.providers.length ? 2 : 0);
  const [kind, setKind] = useState('openrouter');
  const [apiKey, setApiKey] = useState('');
  const [baseUrl, setBaseUrl] = useState('');
  const [autonomy, setAutonomy] = useState(1);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const finish = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.patch('/settings', { onboardingComplete: true, autonomyLevel: autonomy });
      await onDone();
    } catch (cause) {
      setError((cause as Error).message);
    } finally {
      setBusy(false);
    }
  };

  const addKey = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.post('/providers', {
        kind,
        apiKey: apiKey.trim() || undefined,
        baseUrl: baseUrl.trim() || undefined,
      });
      notify('Provider added');
      setStep(2);
    } catch (cause) {
      setError((cause as Error).message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      title="Welcome to KAAL"
      subtitle="Three quick steps — everything stays on this machine"
      onClose={onClose}
      wide
    >
      <div className="steps-dots">
        {[0, 1, 2].map((index) => (
          <span key={index} className={index <= step ? 'on' : ''} />
        ))}
      </div>

      {step === 0 && (
        <div className="stack">
          <div className="wizard-hero">
            <h1>Your personal AI operating assistant</h1>
            <p>
              KAAL runs natively on Windows, keeps your conversations and memories in a local SQLite
              database, and only calls the AI provider you choose. You stay in control of every tool.
            </p>
          </div>
          <div className="grid cols-3">
            <div className="stat">
              <Icon name="shield" size={18} />
              <div className="stat-label">Local-first</div>
              <div className="stat-hint">Secrets in Windows Credential Manager</div>
            </div>
            <div className="stat">
              <Icon name="agents" size={18} />
              <div className="stat-label">Agentic</div>
              <div className="stat-hint">Plans, executes, verifies</div>
            </div>
            <div className="stat">
              <Icon name="live" size={18} />
              <div className="stat-label">Voice</div>
              <div className="stat-hint">Live Talk with barge-in</div>
            </div>
          </div>
          <div className="row end">
            <button className="btn primary" onClick={() => setStep(1)}>
              Get started
            </button>
          </div>
        </div>
      )}

      {step === 1 && (
        <div className="stack">
          <div className="wizard-hero">
            <h1>Connect an AI provider</h1>
            <p>
              Bring your own key. KAAL supports OpenRouter, OpenAI, Anthropic, Google AI Studio,
              Groq, NVIDIA NIM and any OpenAI-compatible endpoint.
            </p>
          </div>
          <Field label="Provider">
            <select className="select" value={kind} onChange={(event) => setKind(event.target.value)}>
              <option value="openrouter">OpenRouter</option>
              <option value="openai">OpenAI</option>
              <option value="anthropic">Anthropic</option>
              <option value="google">Google AI Studio</option>
              <option value="groq">Groq</option>
              <option value="nvidia">NVIDIA NIM</option>
              <option value="local">Local endpoint</option>
              <option value="openai_compatible">OpenAI-compatible</option>
            </select>
          </Field>
          <Field label="API key" hint="Stored in the OS credential vault, never in the database.">
            <input
              className="input"
              type="password"
              value={apiKey}
              onChange={(event) => setApiKey(event.target.value)}
              placeholder="sk-…"
            />
          </Field>
          <Field label="Base URL (optional)">
            <input
              className="input mono"
              value={baseUrl}
              onChange={(event) => setBaseUrl(event.target.value)}
              placeholder="https://openrouter.ai/api/v1"
            />
          </Field>
          {error && <div className="banner">{error}</div>}
          <div className="row">
            <button className="btn ghost" onClick={() => void finish()}>
              Skip for now
            </button>
            <div className="grow" />
            <button className="btn" onClick={() => setStep(2)}>
              Back
            </button>
            <button
              className="btn primary"
              disabled={busy || (kind !== 'local' && apiKey.trim().length < 8)}
              onClick={() => void addKey()}
            >
              {busy ? 'Saving…' : 'Continue'}
            </button>
          </div>
        </div>
      )}

      {step === 2 && (
        <div className="stack">
          <div className="wizard-hero">
            <h1>Choose how much KAAL may do</h1>
            <p>
              You can change this at any time in Agents. Destructive or input-controlling actions
              always respect these rules.
            </p>
          </div>
          <div className="stack" style={{ gap: 8 }}>
            {[
              { level: 0, name: 'Observe', detail: 'Answer only. No tools may run.' },
              { level: 1, name: 'Ask', detail: 'Propose tools; you approve each action.' },
              { level: 2, name: 'Assist', detail: 'Run read-only tools automatically.' },
              { level: 3, name: 'Trusted', detail: 'Run approved categories unattended.' },
            ].map((option) => (
              <button
                key={option.level}
                className="list-row"
                style={{
                  textAlign: 'left',
                  cursor: 'pointer',
                  borderColor:
                    autonomy === option.level ? 'rgba(139,92,246,.5)' : undefined,
                  background:
                    autonomy === option.level ? 'rgba(139,92,246,.1)' : undefined,
                }}
                onClick={() => setAutonomy(option.level)}
              >
                <div className="grow">
                  <div className="list-title">{option.name}</div>
                  <div className="list-meta">{option.detail}</div>
                </div>
                {autonomy === option.level && <Badge tone="violet">selected</Badge>}
              </button>
            ))}
          </div>
          {error && <div className="banner">{error}</div>}
          <div className="row end">
            <button className="btn" onClick={() => setStep(1)}>
              Back
            </button>
            <button className="btn primary" disabled={busy} onClick={() => void finish()}>
              {busy ? 'Finishing…' : 'Start using KAAL'}
            </button>
          </div>
        </div>
      )}
    </Modal>
  );
}
