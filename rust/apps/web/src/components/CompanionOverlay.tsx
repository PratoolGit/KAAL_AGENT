import { useCallback, useEffect, useRef, useState, type FormEvent, type PointerEvent } from 'react';
import { api } from '../api';
import type { AgentControlStatus, ApprovalRow, TaskRow } from '../types';
import { Badge } from './ui';
import { Icon } from '../icons';

export type CompanionState =
  | 'idle'
  | 'thinking'
  | 'acting'
  | 'verifying'
  | 'paused'
  | 'waiting'
  | 'error';

const POS_KEY = 'kaal.companion.pos';
const COMPACT_KEY = 'kaal.companion.compact';
const ON_TOP_KEY = 'kaal.companion.alwaysOnTop';

interface Position {
  x: number;
  y: number;
}

function loadPosition(): Position {
  try {
    const raw = localStorage.getItem(POS_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<Position>;
      if (typeof parsed.x === 'number' && typeof parsed.y === 'number') {
        return { x: parsed.x, y: parsed.y };
      }
    }
  } catch {
    /* ignore storage errors */
  }
  const width = typeof window !== 'undefined' ? window.innerWidth : 1280;
  const height = typeof window !== 'undefined' ? window.innerHeight : 720;
  return { x: Math.max(16, width - 340), y: Math.max(68, height - 290) };
}

function loadBool(key: string, fallback: boolean): boolean {
  try {
    const raw = localStorage.getItem(key);
    if (raw === '1') return true;
    if (raw === '0') return false;
  } catch {
    /* ignore */
  }
  return fallback;
}

export function deriveCompanionState(
  agentStatus: AgentControlStatus | null,
  approvals: ApprovalRow[],
  tasks: TaskRow[],
  stopping: boolean,
  hasError: boolean,
): CompanionState {
  if (hasError) return 'error';
  if (stopping) return 'waiting';
  if (agentStatus?.paused || agentStatus?.takeover) return 'paused';
  if (approvals.some((a) => a.status === 'pending')) return 'waiting';

  const latestFailed = tasks[0]?.status === 'failed' || tasks[0]?.status === 'error';
  const activeTask = tasks.find((t) =>
    ['running', 'thinking', 'acting', 'verifying', 'queued', 'pending'].includes(t.status),
  );
  if (activeTask) {
    if (activeTask.status === 'verifying') return 'verifying';
    if (activeTask.status === 'thinking') return 'thinking';
    return 'acting';
  }
  if ((agentStatus?.activeRuns ?? 0) > 0) return 'acting';
  if (latestFailed) return 'error';
  return 'idle';
}

function stateTone(state: CompanionState): 'default' | 'cyan' | 'violet' | 'green' | 'amber' | 'red' {
  switch (state) {
    case 'thinking':
      return 'violet';
    case 'acting':
      return 'cyan';
    case 'verifying':
      return 'green';
    case 'paused':
      return 'amber';
    case 'waiting':
      return 'amber';
    case 'error':
      return 'red';
    default:
      return 'default';
  }
}

export interface CompanionOverlayProps {
  approvals: ApprovalRow[];
  tasks?: TaskRow[];
  stopping: boolean;
  onEmergencyStop: () => Promise<void>;
  onClose: () => void;
  notify: (message: string, tone?: 'success' | 'error') => void;
}

export function CompanionOverlay({
  approvals,
  tasks = [],
  stopping,
  onEmergencyStop,
  onClose,
  notify,
}: CompanionOverlayProps) {
  const [status, setStatus] = useState<AgentControlStatus | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [steerNote, setSteerNote] = useState('');
  const [steering, setSteering] = useState(false);
  const [pos, setPos] = useState<Position>(loadPosition);
  const [compact, setCompact] = useState<boolean>(() => loadBool(COMPACT_KEY, false));
  const [alwaysOnTop, setAlwaysOnTop] = useState<boolean>(() => loadBool(ON_TOP_KEY, true));
  const dragRef = useRef<{ offsetX: number; offsetY: number; pointerId: number } | null>(null);

  const loadStatus = useCallback(async () => {
    try {
      const data = await api.get<AgentControlStatus>('/agent/status');
      setStatus(data);
      setStatusError(null);
    } catch (error) {
      setStatusError((error as Error).message);
    }
  }, []);

  useEffect(() => {
    void loadStatus();
    const timer = window.setInterval(() => void loadStatus(), 4000);
    return () => window.clearInterval(timer);
  }, [loadStatus]);

  useEffect(() => {
    try {
      localStorage.setItem(COMPACT_KEY, compact ? '1' : '0');
    } catch {
      /* ignore */
    }
  }, [compact]);

  useEffect(() => {
    try {
      localStorage.setItem(ON_TOP_KEY, alwaysOnTop ? '1' : '0');
    } catch {
      /* ignore */
    }
  }, [alwaysOnTop]);

  const onHeaderPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if ((event.target as HTMLElement).closest('button')) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    dragRef.current = {
      offsetX: event.clientX - pos.x,
      offsetY: event.clientY - pos.y,
      pointerId: event.pointerId,
    };
  };

  const onHeaderPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current || dragRef.current.pointerId !== event.pointerId) return;
    const maxX = Math.max(8, window.innerWidth - 220);
    const maxY = Math.max(8, window.innerHeight - 60);
    const next = {
      x: Math.min(maxX, Math.max(8, event.clientX - dragRef.current.offsetX)),
      y: Math.min(maxY, Math.max(8, event.clientY - dragRef.current.offsetY)),
    };
    setPos(next);
  };

  const onHeaderPointerUp = (event: PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current || dragRef.current.pointerId !== event.pointerId) return;
    dragRef.current = null;
    try {
      localStorage.setItem(POS_KEY, JSON.stringify(pos));
    } catch {
      /* ignore */
    }
  };

  const runControl = async (endpoint: '/agent/pause' | '/agent/resume' | '/agent/takeover', label: string) => {
    setBusy(true);
    try {
      const res = await api.post<{ paused: boolean; takeover: boolean }>(endpoint);
      setStatus((prev) => ({
        paused: res.paused,
        takeover: res.takeover,
        activeRuns: prev?.activeRuns ?? 0,
      }));
      setStatusError(null);
      notify(label);
    } catch (error) {
      const msg = (error as Error).message;
      setStatusError(msg);
      notify(msg, 'error');
    } finally {
      setBusy(false);
    }
  };

  const handleSteer = async (event: FormEvent) => {
    event.preventDefault();
    const note = steerNote.trim();
    if (!note) return;
    setSteering(true);
    try {
      await api.post<{ queued: true }>('/agent/steer', { note });
      setSteerNote('');
      notify('Steering note queued');
    } catch (error) {
      const msg = (error as Error).message;
      setStatusError(msg);
      notify(msg, 'error');
    } finally {
      setSteering(false);
    }
  };

  const state = deriveCompanionState(status, approvals, tasks, stopping, Boolean(statusError));
  const pendingCount = approvals.filter((a) => a.status === 'pending').length;

  return (
    <aside
      className={`companion-overlay ${compact ? 'compact' : ''}`}
      style={{
        left: `${pos.x}px`,
        top: `${pos.y}px`,
        zIndex: alwaysOnTop ? 90 : 40,
      }}
      aria-label="KAAL Companion"
    >
      <div
        className="companion-head"
        onPointerDown={onHeaderPointerDown}
        onPointerMove={onHeaderPointerMove}
        onPointerUp={onHeaderPointerUp}
      >
        <span className={`companion-state-dot ${state}`} aria-hidden="true" />
        <span className="companion-title">KAAL Companion</span>
        <Badge tone={stateTone(state)}>{state}</Badge>
        <div className="spacer" />
        <button
          type="button"
          className={`icon-btn companion-icon-btn ${alwaysOnTop ? 'pinned' : ''}`}
          aria-pressed={alwaysOnTop}
          aria-label="Always on top"
          title={alwaysOnTop ? 'Always on top enabled' : 'Always on top disabled'}
          onClick={() => setAlwaysOnTop((v) => !v)}
        >
          <Icon name="pin" size={12} />
        </button>
        <button
          type="button"
          className="icon-btn companion-icon-btn"
          aria-label={compact ? 'Expand companion' : 'Compact companion'}
          title={compact ? 'Expand' : 'Compact'}
          onClick={() => setCompact((v) => !v)}
        >
          <Icon name={compact ? 'chevronDown' : 'chevronRight'} size={12} />
        </button>
        <button
          type="button"
          className="icon-btn companion-icon-btn"
          aria-label="Close companion"
          onClick={onClose}
        >
          <Icon name="x" size={12} />
        </button>
      </div>

      {!compact && (
        <div className="companion-body">
          <div className="companion-meta small muted">
            <span>Runs: {status?.activeRuns ?? 0}</span>
            <span>Approvals: {pendingCount}</span>
            {status?.takeover && <Badge tone="amber">takeover</Badge>}
          </div>

          {statusError && (
            <div className="companion-error small" role="alert">
              {statusError}
            </div>
          )}

          <div className="companion-controls">
            <button
              type="button"
              className="btn small"
              disabled={busy}
              onClick={() => void runControl('/agent/pause', 'Agent paused')}
            >
              <Icon name="pause" size={11} /> Pause
            </button>
            <button
              type="button"
              className="btn small"
              disabled={busy}
              onClick={() => void runControl('/agent/resume', 'Agent resumed')}
            >
              <Icon name="play" size={11} /> Resume
            </button>
            <button
              type="button"
              className="btn small"
              disabled={busy}
              onClick={() => void runControl('/agent/takeover', 'Takeover active')}
            >
              <Icon name="shield" size={11} /> Take Over
            </button>
            <button
              type="button"
              className="btn small danger"
              disabled={stopping}
              onClick={() => void onEmergencyStop()}
            >
              <Icon name="stop" size={11} /> {stopping ? 'Stopping…' : 'Stop'}
            </button>
          </div>

          <form className="companion-steer-form" onSubmit={(event) => void handleSteer(event)}>
            <input
              type="text"
              className="input companion-steer-input"
              value={steerNote}
              onChange={(event) => setSteerNote(event.target.value)}
              placeholder="Steer active task…"
              aria-label="Quick steering note"
            />
            <button
              type="submit"
              className="btn small primary"
              disabled={steering || !steerNote.trim()}
              aria-label="Send steering note"
            >
              <Icon name="send" size={12} />
            </button>
          </form>
        </div>
      )}
    </aside>
  );
}
