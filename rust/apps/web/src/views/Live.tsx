import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../api';
import type { ViewProps } from '../App';
import { Badge, Panel } from '../components/ui';
import { KaalOrb } from '../components/KaalOrb';
import { Icon } from '../icons';
import { voicePlayer } from '../voice/player';
import {
  SystemRecognizer,
  detectCapabilities,
  listMicrophones,
  startRecording,
  toWav16kBase64,
  type Recording,
  type VoiceCapabilities,
} from '../voice/speech';

type Phase = 'idle' | 'listening' | 'thinking' | 'speaking' | 'error';
type Mode = 'push' | 'live';
type Engine = 'system' | 'local' | 'openai';

interface Turn {
  who: 'you' | 'kaal';
  text: string;
  at: number;
}

interface BackendVoiceStatus {
  capabilities: {
    free_stt: boolean;
    free_tts: boolean;
    stt_provider: string;
    tts_provider: string;
    note: string;
    local: { available: boolean; detail: string; binary: string | null; model: string | null };
    providers: { id: string; label: string; available: boolean; detail: string; free: boolean }[];
  };
  localTts?: { available: boolean; engine: string | null; detail: string };
  openaiKey: boolean;
}

interface LocalStatus {
  local: { available: boolean; detail: string; binary: string | null; model: string | null };
  modelsDir: string;
}

/** Levels above this RMS count as speech; calibrated for a normal headset mic. */
const SPEECH_THRESHOLD = 0.045;
/** Barge-in needs a louder, longer signal so KAAL's own voice cannot trigger it. */
const BARGE_THRESHOLD = 0.11;
const BARGE_MS = 620;
const TTS_GRACE_MS = 650;
const SILENCE_MS = 1150;
const MAX_UTTERANCE_MS = 30_000;

export function LiveView({ boot, notify, refresh }: ViewProps) {
  const voice = boot.settings.voice;
  const [mode, setMode] = useState<Mode>(voice.pushToTalk ? 'push' : 'live');
  const [phase, setPhase] = useState<Phase>('idle');
  const [turns, setTurns] = useState<Turn[]>([]);
  const [partial, setPartial] = useState('');
  const [level, setLevel] = useState(0);
  const [caps, setCaps] = useState<VoiceCapabilities | null>(null);
  const [status, setStatus] = useState<BackendVoiceStatus | null>(null);
  const [local, setLocal] = useState<LocalStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [mics, setMics] = useState<MediaDeviceInfo[]>([]);
  const [engineChoice, setEngineChoice] = useState<'auto' | Engine>('auto');
  const [activeEngine, setActiveEngine] = useState<Engine | null>(null);
  const [typedPrompt, setTypedPrompt] = useState('');

  const recognizer = useRef<SystemRecognizer | null>(null);
  const recording = useRef<Recording | null>(null);
  const session = useRef(0);
  const liveLoop = useRef(false);
  const meterTimer = useRef<number | null>(null);
  const transcriptEnd = useRef<HTMLDivElement | null>(null);

  const voiceRate = voice.speechRate ?? 1;
  const voiceVolume = voice.volume ?? 1;
  const micId = voice.inputDevice ?? null;

  const refreshVoice = useCallback(async () => {
    try {
      const [capabilities, backend, localStatus] = await Promise.all([
        detectCapabilities(),
        api.get<BackendVoiceStatus>('/voice/status?systemTts=true&systemStt=true'),
        api.get<LocalStatus>('/voice/local').catch(() => null),
      ]);
      setCaps(capabilities);
      setStatus(backend);
      setLocal(localStatus);
    } catch (cause) {
      setError((cause as Error).message);
    }
  }, []);

  useEffect(() => {
    void refreshVoice();
    void listMicrophones()
      .then(setMics)
      .catch(() => setMics([]));
    const recorderRef = recording;
    return () => {
      session.current += 1;
      liveLoop.current = false;
      stopMeter();
      recorderRef.current?.cancel();
      recorderRef.current = null;
      recognizer.current?.abort();
      voicePlayer.stop();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    transcriptEnd.current?.scrollIntoView({ block: 'end', behavior: 'smooth' });
  }, [turns.length, partial]);

  const stopMeter = () => {
    if (meterTimer.current !== null) {
      window.clearInterval(meterTimer.current);
      meterTimer.current = null;
    }
  };

  /** Which recognizer will run, in order of preference. */
  const resolveEngine = (): Engine => {
    if (engineChoice !== 'auto') return engineChoice;
    if (caps?.recognition) return 'system';
    if (status?.capabilities.local.available) return 'local';
    if (status?.openaiKey) return 'openai';
    return 'local';
  };

  const pushTurn = (turn: Turn) => setTurns((current) => [...current, turn]);

  /** Watch the microphone while KAAL speaks; yields audio if the user speaks. */
  const startBargeMonitor = async (): Promise<{ stop: () => Promise<Blob | null> } | null> => {
    try {
      const rec = await startRecording(micId);
      const startedAt = performance.now();
      let loudSince: number | null = null;
      let triggered = false;
      const timer = window.setInterval(() => {
        const now = performance.now();
        setLevel(rec.level());
        if (now - startedAt < TTS_GRACE_MS) return;
        if (rec.level() > BARGE_THRESHOLD) {
          loudSince ??= now;
          if (now - loudSince > BARGE_MS) triggered = true;
        } else {
          loudSince = null;
        }
      }, 80);
      return {
        stop: async () => {
          window.clearInterval(timer);
          if (!triggered) {
            rec.cancel();
            return null;
          }
          voicePlayer.stop();
          return rec.stop();
        },
      };
    } catch {
      return null;
    }
  };

  const handleAudio = async (blob: Blob) => {
    const token = session.current;
    setPhase('thinking');
    try {
      const audioBase64 = await toWav16kBase64(blob);
      const transcript = await api.post<{ text: string; provider: string }>('/voice/transcribe', {
        audioBase64,
        mime: 'audio/wav',
        provider: 'auto',
      });
      if (token !== session.current) return;
      await handleUtterance(transcript.text);
    } catch (cause) {
      if (token !== session.current) return;
      setPhase('error');
      setError((cause as Error).message);
      liveLoop.current = false;
    }
  };

  const speak = async (text: string): Promise<boolean> => {
    setPhase('speaking');
    const barge = voice.bargeIn && mode === 'live' ? await startBargeMonitor() : null;
    const ok = await voicePlayer.speak(text, {
      id: `live-${Date.now()}`,
      ttsProvider: voice.ttsProvider,
      voiceURI: voice.ttsVoice,
      rate: voiceRate,
      volume: voiceVolume,
    });
    if (barge) {
      const heard = await barge.stop();
      if (heard) {
        voicePlayer.stop();
        void handleAudio(heard);
        return false;
      }
    }
    if (!ok) {
      const snap = voicePlayer.getSnapshot();
      setError(
        snap.error ??
          'Speech output failed. Check system voices in Windows Settings, install Piper TTS, or add an OpenAI key.',
      );
      setPhase('error');
      return false;
    }
    return true;
  };

  const handleUtterance = async (raw: string) => {
    const text = raw.trim();
    const token = session.current;
    setPartial('');
    if (!text) {
      setPhase('idle');
      if (liveLoop.current) void beginCapture('live');
      return;
    }
    pushTurn({ who: 'you', text, at: Date.now() });
    setPhase('thinking');
    try {
      const answer = await api.post<{ answer: string }>('/live/respond', { text });
      if (token !== session.current) return;
      pushTurn({ who: 'kaal', text: answer.answer, at: Date.now() });
      const finished = await speak(answer.answer);
      if (token !== session.current) return;
      setPhase('idle');
      if (liveLoop.current && finished) void beginCapture('live');
    } catch (cause) {
      if (token !== session.current) return;
      setPhase('error');
      setError((cause as Error).message);
      liveLoop.current = false;
    }
  };

  const beginCapture = async (captureMode: Mode) => {
    setError(null);
    const engine = resolveEngine();
    setActiveEngine(engine);
    const token = session.current;

    if (engine === 'system') {
      setPhase('listening');
      const recognizerSession = new SystemRecognizer();
      recognizer.current = recognizerSession;
      recognizerSession.start(
        {
          onPartial: (text) => setPartial(text),
          onFinal: (text) => {
            if (token !== session.current) return;
            void handleUtterance(text);
          },
          onError: (message) => {
            setError(message);
            setPhase('error');
            liveLoop.current = false;
          },
          onEnd: () => {
            setPhase((current) => (current === 'listening' ? 'idle' : current));
          },
        },
        'en-US',
      );
      return;
    }

    try {
      const rec = await startRecording(micId);
      recording.current = rec;
      setPhase('listening');
      const startedAt = performance.now();
      let speechSeen = false;
      let lastLoud = startedAt;
      stopMeter();
      meterTimer.current = window.setInterval(() => {
        const value = rec.level();
        setLevel(value);
        const now = performance.now();
        if (value > SPEECH_THRESHOLD) {
          speechSeen = true;
          lastLoud = now;
        }
        const silent = speechSeen && now - lastLoud > SILENCE_MS;
        const tooLong = now - startedAt > MAX_UTTERANCE_MS;
        if (captureMode === 'live' && speechSeen && (silent || tooLong)) {
          void finishCapture();
        }
      }, 90);
    } catch (cause) {
      setPhase('error');
      setError(describeMicError(cause as Error));
      liveLoop.current = false;
    }
  };

  const finishCapture = async () => {
    stopMeter();
    const rec = recording.current;
    recording.current = null;
    setLevel(0);
    if (!rec) {
      setPhase('idle');
      return;
    }
    setPhase('thinking');
    const blob = await rec.stop();
    void handleAudio(blob);
  };

  const cancelCapture = () => {
    stopMeter();
    recording.current?.cancel();
    recording.current = null;
    recognizer.current?.abort();
    recognizer.current = null;
    setPartial('');
    setLevel(0);
    setPhase('idle');
  };

  const toggleMode = (next: Mode) => {
    setMode(next);
    liveLoop.current = false;
    if (phase !== 'idle') cancelCapture();
    void saveVoice({ pushToTalk: next === 'push', handsFree: next === 'live' });
  };

  const start = () => {
    if (phase === 'listening') {
      if (activeEngine === 'system') recognizer.current?.stop();
      else void finishCapture();
      return;
    }
    liveLoop.current = mode === 'live';
    void beginCapture(mode);
  };

  const interrupt = () => {
    session.current += 1;
    liveLoop.current = false;
    voicePlayer.stop();
    cancelCapture();
    setTurns((current) => [...current, { who: 'kaal', text: '— interrupted —', at: Date.now() }]);
  };

  const saveVoice = async (patch: Record<string, unknown>) => {
    try {
      await api.patch('/settings', { voice: { ...voice, ...patch } });
      await refresh();
    } catch (cause) {
      notify((cause as Error).message, 'error');
    }
  };

  const testVoice = async () => {
    const ok = await voicePlayer.speak(
      'KAAL voice check. This is the voice that will read your answers.',
      {
        id: 'live-test',
        ttsProvider: voice.ttsProvider,
        voiceURI: voice.ttsVoice,
        rate: voiceRate,
        volume: voiceVolume,
      },
    );
    if (!ok) {
      notify(voicePlayer.getSnapshot().error ?? 'No speech voice is available on this machine.', 'error');
    }
  };

  const engine = activeEngine ?? resolveEngine();
  const canListen = Boolean(
    caps?.recognition || status?.capabilities.local.available || status?.openaiKey,
  );
  const notice = status?.capabilities.local.available
    ? caps?.notes.find((note) => note.includes('recognizer')) ?? null
    : (status?.capabilities.local.detail ?? caps?.notes[0] ?? null);

  return (
    <div className="live-wrap">
      <div className="stack" style={{ minHeight: 0 }}>
        <div className="orb-stage">
          <div className="row between" style={{ position: 'absolute', top: 14, left: 16, right: 16, gap: 8, flexWrap: 'wrap' }}>
            <Badge tone={!canListen ? 'amber' : engine === 'openai' ? 'violet' : 'green'}>
              {!canListen
                ? 'no recognizer'
                : engine === 'system'
                  ? 'free · webview recognizer'
                  : engine === 'local'
                    ? 'free · local model'
                    : 'cloud · openai'}
            </Badge>
            <Badge tone={phase === 'error' ? 'red' : phase === 'idle' ? 'default' : 'cyan'}>
              {phase === 'idle' ? 'ready' : phase}
            </Badge>
          </div>
          <KaalOrb size={172} phase={phase} level={level} />
          <div className="level" aria-hidden="true">
            {Array.from({ length: 40 }).map((_, index) => {
              const centerDist = Math.abs(index - 19.5) / 20;
              const envelope = 1 - centerDist * 0.65;
              const wave = 0.45 + 0.55 * Math.abs(Math.sin(index * 0.62));
              const activeH = phase === 'listening' ? 4 + wave * envelope * level * 210 : phase === 'speaking' ? 6 + wave * envelope * 22 : phase === 'thinking' ? 5 + wave * envelope * 10 : 3;
              return <span key={index} style={{ height: Math.max(3, Math.min(44, activeH)) }} />;
            })}
          </div>

          <div className="segmented" role="tablist" aria-label="Voice mode">
            <button
              className={`segment ${mode === 'push' ? 'active' : ''}`}
              onClick={() => toggleMode('push')}
              role="tab"
              aria-selected={mode === 'push'}
            >
              Push to talk
            </button>
            <button
              className={`segment ${mode === 'live' ? 'active' : ''}`}
              onClick={() => toggleMode('live')}
              role="tab"
              aria-selected={mode === 'live'}
            >
              Live Talk
            </button>
          </div>

          <div className="row" style={{ justifyContent: 'center' }}>
            <button
              className={`mic-btn ${phase === 'listening' ? 'recording' : ''}`}
              onClick={start}
              disabled={!canListen || phase === 'thinking'}
              aria-label={phase === 'listening' ? 'Stop and send' : 'Start talking'}
            >
              <Icon name={phase === 'listening' ? 'stop' : 'live'} size={20} />
            </button>
            {phase === 'speaking' && (
              <button className="btn danger" onClick={interrupt}>
                <Icon name="x" size={14} /> Interrupt
              </button>
            )}
            {phase !== 'idle' && phase !== 'speaking' && (
              <button className="btn ghost small" onClick={cancelCapture}>
                Cancel
              </button>
            )}
          </div>

          <div className="voice-meta" style={{ textAlign: 'center', flexWrap: 'wrap', justifyContent: 'center' }}>
            <span>
              {mode === 'push'
                ? 'Click the microphone, speak, then click stop.'
                : 'Hands-free: KAAL listens, answers, then listens again.'}
            </span>
            {voice.bargeIn && mode === 'live' && <span>· barge-in on</span>}
          </div>
        </div>

        {!canListen && (
          <div className="banner">
            <Icon name="shield" size={16} />
            <span>
              {status?.capabilities.note ??
                'No recognizer is available. Install whisper.cpp with a model, or add an OpenAI key.'}{' '}
              You can still type below to hear spoken replies.
            </span>
          </div>
        )}
        {canListen && notice && (
          <div className="banner info">
            <Icon name="info" size={16} />
            <span>{notice}</span>
          </div>
        )}
        {error && (
          <div className="banner error">
            <Icon name="x" size={16} />
            <span>{error}</span>
          </div>
        )}
      </div>

      <div className="stack" style={{ minHeight: 0 }}>
        <Panel
          title="Conversation"
          subtitle="Spoken turns and quick typed voice prompts"
          tight
          actions={
            turns.length > 0 ? (
              <button
                className="btn ghost small"
                onClick={() => {
                  setTurns([]);
                  setError(null);
                }}
              >
                Clear
              </button>
            ) : undefined
          }
        >
          <div className="transcript" style={{ maxHeight: 280 }} aria-live="polite" aria-label="Voice transcript">
            {turns.length === 0 && !partial ? (
              <div className="empty">
                <Icon name="live" size={20} />
                <strong>Nothing spoken yet</strong>
                <p>
                  Press the microphone or type a message below to hear KAAL answer aloud with your
                  selected voice engine.
                </p>
              </div>
            ) : (
              turns.map((turn, index) => (
                <div
                  key={`${turn.at}-${index}`}
                  className={`turn ${turn.who === 'you' ? 'user' : ''}`}
                >
                  <div className="who">{turn.who === 'you' ? 'You' : 'KAAL'}</div>
                  {turn.text}
                </div>
              ))
            )}
            {partial && (
              <div className="turn user" style={{ opacity: 0.75 }}>
                <div className="who">You · listening</div>
                {partial}
              </div>
            )}
            <div ref={transcriptEnd} />
          </div>
          <div className="row" style={{ gap: 8, marginTop: 12, paddingTop: 12, borderTop: '1px solid var(--line-subtle)' }}>
            <input
              className="input"
              placeholder="Or type to speak with KAAL…"
              aria-label="Type a prompt for voice reply"
              value={typedPrompt}
              disabled={phase === 'thinking'}
              onChange={(event) => setTypedPrompt(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter' && typedPrompt.trim()) {
                  const text = typedPrompt;
                  setTypedPrompt('');
                  setError(null);
                  void handleUtterance(text);
                }
              }}
            />
            <button
              type="button"
              className="btn primary small"
              disabled={!typedPrompt.trim() || phase === 'thinking'}
              onClick={() => {
                const text = typedPrompt;
                setTypedPrompt('');
                setError(null);
                void handleUtterance(text);
              }}
            >
              <Icon name="send" size={13} /> Ask
            </button>
          </div>
        </Panel>

        <Panel title="Voice" subtitle="Applies to Live Talk and spoken chat replies" tight>
          <div className="stack" style={{ gap: 12 }}>
            <label className="field">
              <span>Voice</span>
              <div className="row">
                <select
                  className="select"
                  value={voice.ttsVoice ?? ''}
                  onChange={(event) => void saveVoice({ ttsVoice: event.target.value || null })}
                  disabled={!caps?.synthesis && !status?.localTts?.available && !status?.openaiKey}
                >
                  <option value="">
                    {caps?.synthesis
                      ? 'System default'
                      : status?.localTts?.available
                        ? `Local default (${status.localTts.engine})`
                        : status?.openaiKey
                          ? 'OpenAI default (alloy)'
                          : 'No voices detected'}
                  </option>
                  {(caps?.voices ?? []).map((option) => (
                    <option key={option.voiceURI} value={option.voiceURI}>
                      {option.name}
                      {option.localService ? ' · offline' : ' · online'}
                    </option>
                  ))}
                </select>
                <button
                  className="btn small"
                  disabled={!caps?.synthesis && !status?.localTts?.available && !status?.openaiKey}
                  onClick={() => void testVoice()}
                >
                  Test
                </button>
              </div>
            </label>

            <div className="row" style={{ gap: 14 }}>
              <label className="field grow">
                <span>Speed · {voiceRate.toFixed(2)}×</span>
                <input
                  className="slider"
                  type="range"
                  min={0.5}
                  max={2}
                  step={0.05}
                  value={voiceRate}
                  onChange={(event) => void saveVoice({ speechRate: Number(event.target.value) })}
                />
              </label>
              <label className="field grow">
                <span>Volume · {Math.round(voiceVolume * 100)}%</span>
                <input
                  className="slider"
                  type="range"
                  min={0}
                  max={1}
                  step={0.05}
                  value={voiceVolume}
                  onChange={(event) => void saveVoice({ volume: Number(event.target.value) })}
                />
              </label>
            </div>

            <div className="row">
              <span className="small muted">Speak replies in Chat</span>
              <button
                className={`switch ${voice.autoSpeak ? 'on' : ''}`}
                aria-pressed={voice.autoSpeak}
                aria-label="Speak chat replies"
                onClick={() => void saveVoice({ autoSpeak: !voice.autoSpeak })}
              />
              <span className="small muted">Barge-in</span>
              <button
                className={`switch ${voice.bargeIn ? 'on' : ''}`}
                aria-pressed={voice.bargeIn}
                aria-label="Barge in"
                onClick={() => void saveVoice({ bargeIn: !voice.bargeIn })}
              />
            </div>

            <div className="row">
              <label className="field grow">
                <span>Recognizer</span>
                <select
                  className="select"
                  value={engineChoice}
                  onChange={(event) => setEngineChoice(event.target.value as 'auto' | Engine)}
                >
                  <option value="auto">Automatic ({describeEngine(resolveEngine())})</option>
                  <option value="system" disabled={!caps?.recognition}>
                    Webview recognizer{caps?.recognition ? '' : ' · unavailable'}
                  </option>
                  <option value="local" disabled={!status?.capabilities.local.available}>
                    Local Whisper{status?.capabilities.local.available ? '' : ' · not installed'}
                  </option>
                  <option value="openai" disabled={!status?.openaiKey}>
                    OpenAI Whisper{status?.openaiKey ? '' : ' · no key'}
                  </option>
                </select>
              </label>
              <label className="field grow">
                <span>Microphone</span>
                <select
                  className="select"
                  value={micId ?? ''}
                  onChange={(event) => void saveVoice({ inputDevice: event.target.value || null })}
                >
                  <option value="">System default</option>
                  {mics.map((device, index) => (
                    <option key={device.deviceId || index} value={device.deviceId}>
                      {device.label || `Input ${index + 1}`}
                    </option>
                  ))}
                </select>
              </label>
            </div>

            <dl className="kv">
              <dt>Synthesis</dt>
              <dd>
                {caps?.synthesis
                  ? `${caps.voices.length} browser voice${caps.voices.length === 1 ? '' : 's'}`
                  : 'no browser voices'}
                {status?.localTts?.available ? ` · local: ${status.localTts.engine}` : ''}
              </dd>
              <dt>Recognition</dt>
              <dd>
                {engine === 'system'
                  ? 'webview speech service'
                  : engine === 'local'
                    ? local?.local.available
                      ? 'whisper.cpp on this PC'
                      : 'whisper.cpp not installed'
                    : 'OpenAI Whisper'}
              </dd>
              <dt>Key required</dt>
              <dd>{status?.openaiKey ? 'OpenAI key present (optional)' : 'none'}</dd>
            </dl>
            <button className="btn small" onClick={() => void refreshVoice()}>
              <Icon name="refresh" size={13} /> Re-detect
            </button>
          </div>
        </Panel>
      </div>
    </div>
  );
}

function describeEngine(engine: Engine): string {
  switch (engine) {
    case 'system':
      return 'webview recognizer';
    case 'local':
      return 'local Whisper';
    default:
      return 'OpenAI Whisper';
  }
}

function describeMicError(error: Error): string {
  const name = error.name;
  if (name === 'NotAllowedError' || name === 'SecurityError') {
    return 'Microphone access was blocked. Allow it in Windows Settings → Privacy → Microphone, then try again.';
  }
  if (name === 'NotFoundError') {
    return 'No microphone was found. Connect one or pick another input device.';
  }
  if (name === 'NotReadableError') {
    return 'The microphone is in use by another application.';
  }
  return `Microphone unavailable: ${error.message}`;
}
