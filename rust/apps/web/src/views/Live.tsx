import { useEffect, useRef, useState } from 'react';
import { api, blobToBase64 } from '../api';
import type { ViewProps } from '../App';
import { Badge, Panel } from '../components/ui';
import { Icon } from '../icons';

type Phase = 'idle' | 'listening' | 'thinking' | 'speaking' | 'error';

interface Turn {
  who: 'you' | 'kaal';
  text: string;
}

interface VoiceStatus {
  stt: boolean;
  tts: boolean;
  provider?: string;
  note: string;
  wakeWord: string | null;
  handsFree: boolean;
}

export function LiveView({ boot, notify, refresh }: ViewProps) {
  const [phase, setPhase] = useState<Phase>('idle');
  const [turns, setTurns] = useState<Turn[]>([]);
  const [status, setStatus] = useState<VoiceStatus | null>(null);
  const [levels, setLevels] = useState<number[]>(Array.from({ length: 24 }, () => 3));
  const [handsFree, setHandsFree] = useState(boot.settings.voice.handsFree);
  const [wakeWord, setWakeWord] = useState(boot.settings.voice.wakeWord ?? '');
  const [error, setError] = useState<string | null>(null);

  const mediaRef = useRef<MediaRecorder | null>(null);
  const chunks = useRef<Blob[]>([]);
  const audioCtx = useRef<AudioContext | null>(null);
  const analyser = useRef<AnalyserNode | null>(null);
  const streamRef = useRef<MediaStream | null>(null);
  const frame = useRef<number | null>(null);
  const player = useRef<HTMLAudioElement | null>(null);

  useEffect(() => {
    void api
      .get<VoiceStatus>('/voice/status')
      .then(setStatus)
      .catch((cause: Error) => setError(cause.message));
  }, []);

  useEffect(
    () => () => {
      if (frame.current) cancelAnimationFrame(frame.current);
      streamRef.current?.getTracks().forEach((track) => track.stop());
      void audioCtx.current?.close();
    },
    [],
  );

  const meter = () => {
    if (!analyser.current) return;
    const data = new Uint8Array(analyser.current.frequencyBinCount);
    analyser.current.getByteFrequencyData(data);
    const bars = 24;
    const step = Math.max(1, Math.floor(data.length / bars));
    const next: number[] = [];
    for (let i = 0; i < bars; i += 1) {
      let sum = 0;
      for (let j = 0; j < step; j += 1) sum += data[i * step + j] ?? 0;
      next.push(3 + (sum / step / 255) * 34);
    }
    setLevels(next);
    frame.current = requestAnimationFrame(meter);
  };

  const startListening = async () => {
    setError(null);
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: { echoCancellation: true, noiseSuppression: true },
      });
      streamRef.current = stream;
      const ctx = new AudioContext();
      audioCtx.current = ctx;
      const source = ctx.createMediaStreamSource(stream);
      const node = ctx.createAnalyser();
      node.fftSize = 512;
      source.connect(node);
      analyser.current = node;
      meter();

      const recorder = new MediaRecorder(stream);
      chunks.current = [];
      recorder.ondataavailable = (event) => {
        if (event.data.size > 0) chunks.current.push(event.data);
      };
      recorder.start();
      mediaRef.current = recorder;
      setPhase('listening');
    } catch (cause) {
      setPhase('error');
      setError(
        `Microphone unavailable: ${(cause as Error).message}. Check Windows privacy settings for microphone access.`,
      );
    }
  };

  const stopListening = async () => {
    const recorder = mediaRef.current;
    if (!recorder) return;
    setPhase('thinking');
    const blob = await new Promise<Blob>((resolve) => {
      recorder.onstop = () => resolve(new Blob(chunks.current, { type: recorder.mimeType }));
      recorder.stop();
    });
    streamRef.current?.getTracks().forEach((track) => track.stop());
    streamRef.current = null;
    if (frame.current) cancelAnimationFrame(frame.current);
    frame.current = null;
    setLevels(Array.from({ length: 24 }, () => 3));
    mediaRef.current = null;

    try {
      const audioBase64 = await blobToBase64(blob);
      const transcript = await api.post<{ text: string }>('/voice/transcribe', {
        audioBase64,
        mime: blob.type || 'audio/webm',
      });
      const text = transcript.text.trim();
      if (!text) {
        setPhase('idle');
        notify('No speech detected', 'error');
        return;
      }
      setTurns((current) => [...current, { who: 'you', text }]);
      const answer = await api.post<{ answer: string }>('/live/respond', { text });
      setTurns((current) => [...current, { who: 'kaal', text: answer.answer }]);
      await speak(answer.answer);
      if (handsFree) {
        window.setTimeout(() => void startListening(), 350);
      } else {
        setPhase('idle');
      }
    } catch (cause) {
      setPhase('error');
      setError((cause as Error).message);
    }
  };

  const speak = async (text: string) => {
    try {
      setPhase('speaking');
      const clip = await api.post<{ mime: string; audioBase64: string }>('/live/speak', {
        text,
        voice: boot.settings.voice.ttsVoice ?? undefined,
      });
      const audio = new Audio(`data:${clip.mime};base64,${clip.audioBase64}`);
      player.current = audio;
      await new Promise<void>((resolve) => {
        audio.onended = () => resolve();
        audio.onerror = () => resolve();
        void audio.play().catch(() => resolve());
      });
      setPhase('idle');
    } catch (cause) {
      setPhase('error');
      setError((cause as Error).message);
    }
  };

  const interrupt = () => {
    player.current?.pause();
    setPhase('idle');
  };

  const saveVoice = async (patch: Record<string, unknown>) => {
    try {
      await api.patch('/settings', { voice: { ...boot.settings.voice, ...patch } });
      await refresh();
    } catch (cause) {
      notify((cause as Error).message, 'error');
    }
  };

  const orbClass =
    phase === 'listening' ? 'orb listening' : phase === 'speaking' ? 'orb speaking' : 'orb';

  return (
    <div className="live-wrap">
      <div className="stack" style={{ minHeight: 0 }}>
        <div className="orb-stage">
          <div className={orbClass} />
          <div className="level">
            {levels.map((height, index) => (
              <span key={index} style={{ height }} />
            ))}
          </div>
          <div style={{ position: 'absolute', top: 20, left: 22 }}>
            <Badge tone={status?.stt ? 'green' : 'amber'}>
              {status?.stt ? 'speech ready' : 'speech not configured'}
            </Badge>
          </div>
          <div style={{ position: 'absolute', top: 20, right: 22 }}>
            <Badge tone="cyan">{phase}</Badge>
          </div>
        </div>

        <div className="row">
          {phase === 'listening' ? (
            <button className="btn primary" onClick={() => void stopListening()}>
              <Icon name="stop" size={14} /> Stop &amp; send
            </button>
          ) : (
            <button
              className="btn primary"
              disabled={!status?.stt || phase === 'thinking'}
              onClick={() => void startListening()}
            >
              <Icon name="live" size={15} /> Push to talk
            </button>
          )}
          {phase === 'speaking' && (
            <button className="btn danger" onClick={interrupt}>
              <Icon name="x" size={14} /> Interrupt
            </button>
          )}
          <button
            className="btn"
            onClick={() => {
              setTurns([]);
              setError(null);
              setPhase('idle');
            }}
          >
            <Icon name="refresh" size={14} /> Clear
          </button>
        </div>

        {!status?.stt && (
          <div className="banner">
            <Icon name="shield" size={16} />
            <span>
              {status?.note ??
                'Add an OpenAI provider to enable Whisper transcription and speech synthesis.'}
            </span>
          </div>
        )}
        {error && (
          <div className="banner" style={{ borderColor: 'rgba(248,113,113,.4)', color: '#fca5a5' }}>
            <Icon name="x" size={16} />
            <span>{error}</span>
          </div>
        )}
      </div>

      <div className="stack" style={{ minHeight: 0 }}>
        <Panel title="Conversation" subtitle="Spoken turns, transcribed on this machine's behalf" tight>
          <div className="transcript">
            {turns.length === 0 ? (
              <div className="hint">
                Press push to talk and speak. KAAL transcribes with your provider, answers, and
                speaks the reply. Enable hands-free to keep the loop running.
              </div>
            ) : (
              turns.map((turn, index) => (
                <div key={index} className={`turn ${turn.who === 'you' ? 'user' : ''}`}>
                  <div className="who">{turn.who === 'you' ? 'You' : 'KAAL'}</div>
                  {turn.text}
                </div>
              ))
            )}
          </div>
        </Panel>

        <Panel title="Voice settings" tight>
          <div className="stack" style={{ gap: 12 }}>
            <div className="row">
              <span className="small muted">Hands-free</span>
              <button
                className={`switch ${handsFree ? 'on' : ''}`}
                aria-pressed={handsFree}
                aria-label="Hands-free mode"
                onClick={() => {
                  setHandsFree(!handsFree);
                  void saveVoice({ handsFree: !handsFree });
                }}
              />
              <span className="hint">Reopens the microphone after each answer.</span>
            </div>
            <div className="row">
              <span className="small muted">Barge-in</span>
              <button
                className={`switch ${boot.settings.voice.bargeIn ? 'on' : ''}`}
                aria-pressed={boot.settings.voice.bargeIn}
                aria-label="Barge-in"
                onClick={() => void saveVoice({ bargeIn: !boot.settings.voice.bargeIn })}
              />
              <span className="hint">Lets you interrupt KAAL while it speaks.</span>
            </div>
            <label className="field">
              <span>Wake word</span>
              <div className="row">
                <input
                  className="input"
                  value={wakeWord}
                  placeholder="e.g. kaal"
                  onChange={(event) => setWakeWord(event.target.value)}
                />
                <button
                  className="btn small"
                  onClick={() => void saveVoice({ wakeWord: wakeWord.trim() || null })}
                >
                  Save
                </button>
              </div>
              <span className="hint">
                Wake-word listening uses the browser speech recognizer. Push-to-talk always works.
              </span>
            </label>
            <dl className="kv">
              <dt>Provider</dt>
              <dd>{status?.provider ?? 'not configured'}</dd>
              <dt>Transcription</dt>
              <dd>{status?.stt ? 'Whisper (cloud)' : 'unavailable'}</dd>
              <dt>Synthesis</dt>
              <dd>{status?.tts ? 'OpenAI TTS' : 'unavailable'}</dd>
            </dl>
          </div>
        </Panel>
      </div>
    </div>
  );
}
