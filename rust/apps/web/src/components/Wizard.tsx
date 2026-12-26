import { useEffect, useState } from 'react';
import { api } from '../api';
import type { Bootstrap } from '../types';
import { Badge, Field, Modal } from './ui';
import { Icon } from '../icons';
import { detectCapabilities, type VoiceCapabilities } from '../voice/speech';

const PROVIDER_CARDS = [
  { id: 'openrouter', name: 'OpenRouter', hint: 'One key, 100+ models', url: 'https://openrouter.ai/api/v1' },
  { id: 'openai', name: 'OpenAI', hint: 'GPT & Whisper voice', url: 'https://api.openai.com/v1' },
  { id: 'anthropic', name: 'Anthropic', hint: 'Claude models', url: 'https://api.anthropic.com' },
  { id: 'google', name: 'Google AI Studio', hint: 'Gemini models', url: '' },
  { id: 'groq', name: 'Groq', hint: 'Ultra-fast free tier', url: 'https://api.groq.com/openai/v1' },
  { id: 'local', name: 'Local endpoint', hint: 'Ollama / LM Studio — no key', url: 'http://127.0.0.1:11434/v1' },
];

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
  const [autonomy, setAutonomy] = useState(boot.settings.autonomyLevel ?? 1);
  const [autoSpeak, setAutoSpeak] = useState(boot.settings.voice.autoSpeak);
  const [caps, setCaps] = useState<VoiceCapabilities | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void detectCapabilities().then(setCaps);
  }, []);

  const finish = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.patch('/settings', {
        onboardingComplete: true,
        autonomyLevel: autonomy,
        voice: { ...boot.settings.voice, autoSpeak },
      });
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
      notify('Provider connected');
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
      subtitle="Four quick steps — everything stays on this machine"
      onClose={onClose}
      wide
    >
      <nav aria-label="Setup progress" className="steps-dots">
        {[0, 1, 2, 3].map((index) => (
          <span
            key={index}
            className={index <= step ? 'on' : ''}
            aria-current={index === step ? 'step' : undefined}
          />
        ))}
      </nav>

      {step === 0 && (
        <div className="stack">
          <div className="wizard-hero">
            <img
              src="/kaal-icon.png"
              alt="KAAL"
              className="wizard-emblem"
            />
            <h1>Your personal AI operating assistant</h1>
            <p>
              KAAL runs locally, stores conversations and memories in SQLite on your computer, and
              only contacts the AI providers and integrations you explicitly connect.
            </p>
          </div>
          <div className="grid cols-3">
            <div className="stat">
              <Icon name="shield" size={18} />
              <div className="stat-label">Vault-backed</div>
              <div className="stat-hint">Keys in OS credential manager</div>
            </div>
            <div className="stat">
              <Icon name="agents" size={18} />
              <div className="stat-label">Agentic</div>
              <div className="stat-hint">Plans, acts, verifies, asks first</div>
            </div>
            <div className="stat">
              <Icon name="live" size={18} />
              <div className="stat-label">Voice ready</div>
              <div className="stat-hint">Free system voices &amp; Live Talk</div>
            </div>
          </div>
          <div className="row end">
            <button type="button" className="btn ghost" onClick={() => void finish()}>
              Skip setup
            </button>
            <button type="button" className="btn primary" data-autofocus onClick={() => setStep(1)}>
              Get started
            </button>
          </div>
        </div>
      )}

      {step === 1 && (
        <form
          className="stack"
          onSubmit={(event) => {
            event.preventDefault();
            if (kind === 'local' || apiKey.trim().length >= 8) {
              void addKey();
            } else {
              setError('Enter a valid API key (at least 8 characters), or pick Local endpoint.');
            }
          }}
        >
          <div className="wizard-hero">
            <h1>Connect an AI provider</h1>
            <p>
              Pick one to get started — you can add more anytime in Settings. Local endpoints like
              Ollama require no API key.
            </p>
          </div>
          <div className="grid cols-3" style={{ gap: 8 }}>
            {PROVIDER_CARDS.map((card) => (
              <button
                key={card.id}
                type="button"
                className={`card-select ${kind === card.id ? 'active' : ''}`}
                aria-pressed={kind === card.id}
                onClick={() => {
                  setKind(card.id);
                  setBaseUrl(card.url);
                  setError(null);
                }}
              >
                <div className="list-title">{card.name}</div>
                <div className="list-meta">{card.hint}</div>
              </button>
            ))}
          </div>
          <Field
            label={kind === 'local' ? 'API key (optional for local)' : 'API key'}
            hint="Stored in the OS credential vault, never in SQLite."
            error={
              kind !== 'local' && apiKey.trim().length > 0 && apiKey.trim().length < 8
                ? 'API key looks too short (minimum 8 characters).'
                : null
            }
          >
            <input
              className="input"
              type="password"
              value={apiKey}
              autoComplete="off"
              aria-invalid={kind !== 'local' && apiKey.trim().length > 0 && apiKey.trim().length < 8}
              onChange={(event) => {
                setApiKey(event.target.value);
                if (error) setError(null);
              }}
              placeholder={kind === 'local' ? 'Optional' : 'sk-…'}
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
          {error && (
            <div className="banner error" role="alert">
              <Icon name="alert" size={15} />
              <span>{error}</span>
            </div>
          )}
          <div className="row">
            <button type="button" className="btn ghost" onClick={() => setStep(2)}>
              Skip for now
            </button>
            <div className="grow" />
            <button type="button" className="btn" onClick={() => setStep(0)}>
              Back
            </button>
            <button
              type="submit"
              className="btn primary"
              disabled={busy || (kind !== 'local' && apiKey.trim().length < 8)}
            >
              {busy ? 'Saving…' : 'Connect & continue'}
            </button>
          </div>
        </form>
      )}

      {step === 2 && (
        <div className="stack">
          <div className="wizard-hero">
            <h1>Voice &amp; privacy preferences</h1>
            <p>
              KAAL uses free built-in system voices by default. Cloud speech is strictly optional.
            </p>
          </div>
          <div className="row" style={{ gap: 8 }}>
            <Badge tone={caps?.synthesis ? 'green' : 'amber'}>
              {caps?.synthesis ? `${caps.voices.length} system voices detected` : 'No system voices detected'}
            </Badge>
            <Badge tone={caps?.recognition ? 'green' : 'default'}>
              {caps?.recognition ? 'Browser speech input ready' : 'Local Whisper supported in Settings'}
            </Badge>
          </div>
          <button
            type="button"
            className={`card-select ${autoSpeak ? 'active' : ''}`}
            aria-pressed={autoSpeak}
            onClick={() => setAutoSpeak(!autoSpeak)}
          >
            <div className="row between">
              <div className="grow">
                <div className="list-title">Speak chat replies aloud</div>
                <div className="list-meta">
                  Automatically read assistant responses using your selected system voice.
                </div>
              </div>
              <Badge tone={autoSpeak ? 'violet' : 'default'}>{autoSpeak ? 'On' : 'Off'}</Badge>
            </div>
          </button>
          <div className="banner info">
            <Icon name="shield" size={16} />
            <span>
              Memories stay inside your local database and can be inspected, edited, exported, or
              deleted at any time in the Memory tab.
            </span>
          </div>
          <div className="row end">
            <button className="btn" onClick={() => setStep(1)}>
              Back
            </button>
            <button className="btn primary" onClick={() => setStep(3)}>
              Continue
            </button>
          </div>
        </div>
      )}

      {step === 3 && (
        <div className="stack">
          <div className="wizard-hero">
            <h1>Choose how much KAAL may do</h1>
            <p>
              You can change this anytime in Agents. High-risk or destructive actions respect your
              approval rules.
            </p>
          </div>
          <div className="stack" style={{ gap: 8 }}>
            {[
              { level: 0, name: 'Observe', detail: 'Answer only. No tools may run.' },
              { level: 1, name: 'Ask (Recommended)', detail: 'Propose tools; you approve each action.' },
              { level: 2, name: 'Assist', detail: 'Run read-only tools automatically.' },
              { level: 3, name: 'Trusted', detail: 'Run approved categories unattended.' },
            ].map((option) => (
              <button
                key={option.level}
                type="button"
                className={`card-select ${autonomy === option.level ? 'active' : ''}`}
                aria-pressed={autonomy === option.level}
                onClick={() => setAutonomy(option.level)}
              >
                <div className="row between">
                  <div className="grow">
                    <div className="list-title">{option.name}</div>
                    <div className="list-meta">{option.detail}</div>
                  </div>
                  {autonomy === option.level && <Badge tone="violet">selected</Badge>}
                </div>
              </button>
            ))}
          </div>
          {error && <div className="banner">{error}</div>}
          <div className="row end">
            <button className="btn" onClick={() => setStep(2)}>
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
