import { useCallback, useEffect, useMemo, useState } from 'react';
import { api } from '../api';
import type { TaskRow, TaskStep } from '../types';
import type { ViewProps } from '../App';
import {
  Badge,
  ConfirmModal,
  Empty,
  Panel,
  SearchInput,
  SkeletonRows,
  formatTime,
  humanizeStatus,
  riskTone,
} from '../components/ui';
import { Icon } from '../icons';

type Tone = 'green' | 'red' | 'cyan' | 'amber';

const tone = (status: string): Tone =>
  status === 'completed'
    ? 'green'
    : status === 'failed' || status === 'cancelled'
      ? 'red'
      : status === 'running' || status === 'planning' || status === 'verifying'
        ? 'cyan'
        : 'amber';

const ACTIVE_STATUSES = new Set(['running', 'planning', 'pending', 'verifying']);
const FILTERS = ['all', 'running', 'awaiting_approval', 'completed', 'failed', 'cancelled'] as const;
type FilterKey = (typeof FILTERS)[number] | 'issues';

export function TasksView({ notify, approvals, decideApproval, startChatWithPrompt }: ViewProps) {
  const [tasks, setTasks] = useState<TaskRow[]>([]);
  const [selected, setSelected] = useState<TaskRow | null>(null);
  const [steps, setSteps] = useState<TaskStep[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [statusFilter, setStatusFilter] = useState<FilterKey>('all');
  const [confirmDelete, setConfirmDelete] = useState<TaskRow | null>(null);
  const [deleting, setDeleting] = useState(false);

  const loadTasks = useCallback(async () => {
    const data = await api.get<{ tasks: TaskRow[] }>('/tasks?limit=100');
    setTasks(data.tasks);
    setLoadError(null);
    setSelected((current) =>
      current ? data.tasks.find((t) => t.id === current.id) ?? data.tasks[0] ?? null : data.tasks[0] ?? null,
    );
  }, []);

  useEffect(() => {
    void loadTasks()
      .catch((error: Error) => {
        setLoadError(error.message);
        notify(error.message, 'error');
      })
      .finally(() => setLoading(false));
  }, [loadTasks, notify]);

  const loadSteps = useCallback(async (taskId: string) => {
    try {
      const data = await api.get<{ steps: TaskStep[] }>(`/tasks/${taskId}`);
      setSteps(data.steps);
    } catch {
      setSteps([]);
    }
  }, []);

  useEffect(() => {
    if (!selected) {
      setSteps([]);
      return;
    }
    void loadSteps(selected.id);
  }, [selected, loadSteps]);

  // Poll while any task is actively running.
  useEffect(() => {
    const hasActive = tasks.some((t) => ACTIVE_STATUSES.has(t.status));
    if (!hasActive) return;
    const timer = window.setInterval(() => {
      void loadTasks().catch(() => undefined);
      if (selected) void loadSteps(selected.id);
    }, 4000);
    return () => window.clearInterval(timer);
  }, [tasks, selected, loadTasks, loadSteps]);

  useEffect(() => {
    const onStop = () => {
      void loadTasks().catch(() => undefined);
      if (selected) void loadSteps(selected.id);
    };
    window.addEventListener('kaal:emergency-stop', onStop);
    return () => window.removeEventListener('kaal:emergency-stop', onStop);
  }, [selected, loadTasks, loadSteps]);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    return tasks.filter((task) => {
      if (statusFilter === 'running' && !ACTIVE_STATUSES.has(task.status)) return false;
      if (statusFilter === 'issues' && task.status !== 'failed' && task.status !== 'cancelled') return false;
      if (
        statusFilter !== 'all' &&
        statusFilter !== 'running' &&
        statusFilter !== 'issues' &&
        task.status !== statusFilter
      ) {
        return false;
      }
      if (q && !task.objective.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [tasks, query, statusFilter]);

  const selectedApprovals = selected
    ? approvals.filter((item) => item.taskId === selected.id)
    : [];

  const cancelTask = async (id: string) => {
    try {
      await api.post(`/tasks/${id}/cancel`);
      notify('Task marked cancelled');
      await loadTasks();
      if (selected?.id === id) await loadSteps(id);
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const deleteTaskConfirmed = async () => {
    if (!confirmDelete) return;
    setDeleting(true);
    try {
      await api.delete(`/tasks/${confirmDelete.id}`);
      notify('Task deleted');
      setConfirmDelete(null);
      await loadTasks();
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setDeleting(false);
    }
  };

  const copyText = async (value: string) => {
    try {
      await navigator.clipboard.writeText(value);
      notify('Copied to clipboard');
    } catch {
      notify('Could not access clipboard', 'error');
    }
  };

  const counts = useMemo(() => {
    const running = tasks.filter((t) => ACTIVE_STATUSES.has(t.status)).length;
    const awaiting = tasks.filter((t) => t.status === 'awaiting_approval').length;
    const completed = tasks.filter((t) => t.status === 'completed').length;
    const issues = tasks.filter((t) => t.status === 'failed' || t.status === 'cancelled').length;
    return { all: tasks.length, running, awaiting_approval: awaiting, completed, issues };
  }, [tasks]);

  return (
    <div className="stack">
      {loadError && (
        <div className="banner error" role="alert">
          <Icon name="alert" size={15} />
          <span className="grow">Could not load tasks: {loadError}</span>
          <button
            type="button"
            className="btn small"
            onClick={() => {
              setLoading(true);
              void loadTasks().finally(() => setLoading(false));
            }}
          >
            Retry
          </button>
        </div>
      )}

      <div className="stat-strip cols-5" role="group" aria-label="Task summary">
        {(
          [
            { key: 'all', label: 'Total', value: counts.all },
            { key: 'running', label: 'Active', value: counts.running },
            { key: 'awaiting_approval', label: 'Approvals', value: counts.awaiting_approval },
            { key: 'completed', label: 'Completed', value: counts.completed },
            { key: 'issues', label: 'Failed / Stopped', value: counts.issues },
          ] as const
        ).map((item) => (
          <button
            key={item.key}
            type="button"
            className={`stat-strip-item ${statusFilter === item.key ? 'active' : ''}`}
            aria-pressed={statusFilter === item.key}
            onClick={() => setStatusFilter(item.key)}
          >
            <span className="stat-strip-label">{item.label}</span>
            <span className="stat-strip-value">{item.value}</span>
          </button>
        ))}
      </div>

      <div className="row between" style={{ flexWrap: 'wrap', gap: 10 }}>
        <SearchInput
          value={query}
          onChange={setQuery}
          placeholder="Search tasks…"
          ariaLabel="Search tasks"
        />
        <div className="segmented" role="tablist" aria-label="Filter tasks by status">
          {FILTERS.map((filter) => (
            <button
              key={filter}
              type="button"
              role="tab"
              aria-selected={statusFilter === filter}
              className={`segment ${statusFilter === filter ? 'active' : ''}`}
              onClick={() => setStatusFilter(filter)}
            >
              {filter === 'running' ? 'Active' : humanizeStatus(filter)}
            </button>
          ))}
        </div>
      </div>

      <div className="grid cols-2" style={{ alignItems: 'start' }}>
        <Panel title="Task history" subtitle="Every agent run is persisted with its steps" tight>
          {loading ? (
            <SkeletonRows count={4} />
          ) : visible.length === 0 ? (
            <Empty title="No matching tasks" icon="tasks">
              Run KAAL in Execute mode from Chat and the full plan, tool calls and verification
              appear here.
            </Empty>
          ) : (
            <div className="list">
              {visible.map((task) => (
                <button
                  key={task.id}
                  type="button"
                  className={`list-row ${selected?.id === task.id ? 'selected' : ''}`}
                  style={{ textAlign: 'left', cursor: 'pointer' }}
                  aria-current={selected?.id === task.id ? 'true' : undefined}
                  onClick={() => setSelected(task)}
                >
                  <div className="grow">
                    <div className="list-title">{task.objective}</div>
                    <div className="list-meta">
                      {task.mode} · {formatTime(task.createdAt)}
                    </div>
                  </div>
                  <Badge tone={tone(task.status)}>{humanizeStatus(task.status)}</Badge>
                </button>
              ))}
            </div>
          )}
        </Panel>

        <Panel
          title={selected ? 'Execution timeline' : 'Select a task'}
          subtitle={selected ? selected.objective : 'Steps, tools and verification'}
          actions={
            selected && (
              <div className="row" style={{ gap: 6 }}>
                {(ACTIVE_STATUSES.has(selected.status) || selected.status === 'awaiting_approval') && (
                  <button
                    type="button"
                    className="btn small danger"
                    onClick={() => void cancelTask(selected.id)}
                  >
                    <Icon name="stop" size={12} /> Cancel
                  </button>
                )}
                <button
                  type="button"
                  className="btn small"
                  onClick={() => startChatWithPrompt(selected.objective)}
                >
                  <Icon name="refresh" size={12} /> Re-run
                </button>
                <button
                  type="button"
                  className="icon-btn"
                  aria-label="Delete task"
                  onClick={() => setConfirmDelete(selected)}
                >
                  <Icon name="trash" size={13} />
                </button>
              </div>
            )
          }
          tight
        >
          {!selected ? (
            <Empty title="Nothing selected" icon="tasks" />
          ) : (
            <div className="stack">
              <div className="row" style={{ flexWrap: 'wrap', gap: 8 }}>
                <Badge tone={tone(selected.status)}>{humanizeStatus(selected.status)}</Badge>
                <Badge tone="violet">{selected.mode}</Badge>
                <span className="hint">{formatTime(selected.updatedAt)}</span>
              </div>
              {selected.error && (
                <div className="banner error" role="alert">
                  <Icon name="alert" size={14} />
                  <span className="grow">{selected.error}</span>
                  <button
                    type="button"
                    className="icon-btn"
                    style={{ width: 24, height: 24 }}
                    aria-label="Copy error"
                    onClick={() => void copyText(selected.error!)}
                  >
                    <Icon name="copy" size={12} />
                  </button>
                </div>
              )}
              {selectedApprovals.map((item) => (
                <div key={item.id} className="approval-card">
                  <div className="row between" style={{ gap: 8 }}>
                    <span className="approval-card-title">Pending approval: {item.tool}</span>
                    <Badge tone={riskTone(item.risk)}>{item.risk}</Badge>
                  </div>
                  <div className="small muted">{item.summary}</div>
                  {item.actionHash && (
                    <span className="approval-hash" title={`Action hash: ${item.actionHash}`}>
                      hash: {item.actionHash.slice(0, 12)}…
                    </span>
                  )}
                  <pre className="approval-card-args mono">
                    {JSON.stringify(item.arguments, null, 2)}
                  </pre>
                  <div className="row end" style={{ gap: 6 }}>
                    <button
                      type="button"
                      className="btn small"
                      onClick={() => void decideApproval(item.id, 'deny', item.actionHash)}
                    >
                      Deny
                    </button>
                    <button
                      type="button"
                      className="btn primary small"
                      onClick={() => void decideApproval(item.id, 'approve', item.actionHash)}
                    >
                      Approve
                    </button>
                  </div>
                </div>
              ))}
              <div className="timeline connected">
                {steps.length === 0 && <div className="hint">No steps recorded for this task.</div>}
                {steps.map((step) => {
                  const detail = step.error ?? step.result ?? step.status;
                  const isOk = step.status === 'succeeded';
                  const isFail = step.status === 'failed' || step.status === 'cancelled';
                  return (
                    <div className="tl-item" key={step.id}>
                      <div
                        className={`tl-dot ${isOk ? 'ok' : isFail ? 'fail' : 'run'}`}
                      >
                        {isOk ? (
                          <Icon name="check" size={11} />
                        ) : isFail ? (
                          <Icon name="x" size={11} />
                        ) : (
                          <Icon name="play" size={10} />
                        )}
                      </div>
                      <div className="grow" style={{ minWidth: 0 }}>
                        <div className="row between" style={{ gap: 6 }}>
                          <div className="tl-title">
                            {step.index + 1}. {step.title}
                          </div>
                          {(step.error || step.result) && (
                            <button
                              type="button"
                              className="icon-btn"
                              style={{ width: 22, height: 22 }}
                              aria-label={`Copy step ${step.index + 1} result`}
                              title="Copy result"
                              onClick={() => void copyText(detail)}
                            >
                              <Icon name="copy" size={11} />
                            </button>
                          )}
                        </div>
                        <div className="tl-body">
                          {step.tool && <span className="chip mono">{step.tool}</span>} {detail}
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}
        </Panel>
      </div>

      {confirmDelete && (
        <ConfirmModal
          title="Delete task?"
          message={`Remove “${confirmDelete.objective}” and its execution timeline? This cannot be undone.`}
          confirmLabel="Delete"
          danger
          busy={deleting}
          onConfirm={deleteTaskConfirmed}
          onClose={() => setConfirmDelete(null)}
        />
      )}
    </div>
  );
}
