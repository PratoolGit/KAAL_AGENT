import { useCallback, useEffect, useMemo, useState } from 'react';
import { api } from '../api';
import type { AutomationRow, ToolRow, WorkflowStep } from '../types';
import type { ViewProps } from '../App';
import {
  Badge,
  ConfirmModal,
  Empty,
  Field,
  Modal,
  Panel,
  SkeletonRows,
  Toggle,
  formatTime,
} from '../components/ui';
import { Icon } from '../icons';

interface RunRow {
  id: string;
  status: string;
  startedAt: string;
  finishedAt: string | null;
  output: string | null;
  error: string | null;
}

const step = (tool: string): WorkflowStep => ({
  id: crypto.randomUUID(),
  title: tool,
  tool,
  arguments: {},
  condition: null,
  retries: 1,
  continueOnError: false,
});

function validateArgsJson(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  try {
    const parsed: unknown = JSON.parse(trimmed);
    if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
      return 'Arguments must be a JSON object (e.g. {"query": "notes"}).';
    }
    return null;
  } catch {
    return 'Invalid JSON syntax.';
  }
}

export function AutomationsView({ notify, refresh }: ViewProps) {
  const [jobs, setJobs] = useState<AutomationRow[]>([]);
  const [tools, setTools] = useState<ToolRow[]>([]);
  const [runs, setRuns] = useState<Record<string, RunRow[]>>({});
  const [expandedHistory, setExpandedHistory] = useState<Record<string, boolean>>({});
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [runningId, setRunningId] = useState<string | null>(null);
  const [togglingId, setTogglingId] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<AutomationRow | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [form, setForm] = useState({
    name: '',
    description: '',
    trigger: 'schedule',
    cron: '0 9 * * *',
    source: 'github',
    key: 'push',
    steps: [] as WorkflowStep[],
    tool: 'memory.search',
    args: '{}',
  });
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    const data = await api.get<{ automations: AutomationRow[] }>('/automations');
    setJobs(data.automations);
    setLoadError(null);
    void api
      .get<{ tools: ToolRow[] }>('/tools')
      .then((toolData) => setTools(toolData.tools))
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    void load()
      .catch((error: Error) => {
        setLoadError(error.message);
        notify(error.message, 'error');
      })
      .finally(() => setLoading(false));
  }, [load, notify]);

  const argsError = useMemo(() => validateArgsJson(form.args), [form.args]);
  const triggerError = useMemo(() => {
    if (form.trigger === 'schedule' && !form.cron.trim()) return 'Cron expression is required.';
    if (form.trigger === 'event' && (!form.source.trim() || !form.key.trim())) {
      return 'Both source and event key are required.';
    }
    return null;
  }, [form.trigger, form.cron, form.source, form.key]);
  const canCreate = !busy && form.name.trim().length > 0 && !argsError && !triggerError;

  const describe = (job: AutomationRow) =>
    job.trigger.type === 'schedule'
      ? `cron ${job.trigger.cron}`
      : job.trigger.type === 'event'
        ? `${job.trigger.source}:${job.trigger.key}`
        : 'manual';

  const create = async () => {
    if (!canCreate) return;
    setBusy(true);
    try {
      const steps = [...form.steps];
      if (steps.length === 0) {
        steps.push({
          ...step(form.tool),
          arguments: JSON.parse(form.args.trim() || '{}') as Record<string, unknown>,
        });
      }
      await api.post('/automations', {
        name: form.name.trim(),
        description: form.description.trim() || null,
        trigger:
          form.trigger === 'schedule'
            ? { type: 'schedule', cron: form.cron.trim() }
            : form.trigger === 'event'
              ? { type: 'event', source: form.source.trim(), key: form.key.trim() }
              : { type: 'manual' },
        steps,
        enabled: true,
      });
      notify('Automation saved');
      setAdding(false);
      setForm({ ...form, name: '', description: '', steps: [], args: '{}' });
      await load();
      await refresh();
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setBusy(false);
    }
  };

  const toggleEnabled = async (job: AutomationRow, enabled: boolean) => {
    setTogglingId(job.id);
    try {
      await api.patch(`/automations/${job.id}`, { enabled });
      notify(enabled ? `${job.name} resumed` : `${job.name} paused`);
      await load();
      await refresh();
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setTogglingId(null);
    }
  };

  const runNow = async (job: AutomationRow) => {
    setRunningId(job.id);
    try {
      const result = await api.post<{ run: RunRow }>(`/automations/${job.id}/run`);
      notify(`Run ${result.run.status}`);
      const historyData = await api.get<{ runs: RunRow[] }>(`/automations/${job.id}/runs`);
      setRuns((current) => ({ ...current, [job.id]: historyData.runs }));
      setExpandedHistory((current) => ({ ...current, [job.id]: true }));
      await load();
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setRunningId(null);
    }
  };

  const toggleHistory = async (job: AutomationRow) => {
    if (expandedHistory[job.id]) {
      setExpandedHistory((current) => ({ ...current, [job.id]: false }));
      return;
    }
    try {
      const data = await api.get<{ runs: RunRow[] }>(`/automations/${job.id}/runs`);
      setRuns((current) => ({ ...current, [job.id]: data.runs }));
      setExpandedHistory((current) => ({ ...current, [job.id]: true }));
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const removeConfirmed = async () => {
    if (!confirmDelete) return;
    setDeleting(true);
    try {
      await api.delete(`/automations/${confirmDelete.id}`);
      setConfirmDelete(null);
      await load();
      await refresh();
      notify('Automation deleted');
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setDeleting(false);
    }
  };

  return (
    <div className="stack">
      {loadError && (
        <div className="banner error" role="alert">
          <Icon name="alert" size={15} />
          <span className="grow">Could not load automations: {loadError}</span>
          <button
            type="button"
            className="btn small"
            onClick={() => {
              setLoading(true);
              void load().finally(() => setLoading(false));
            }}
          >
            Retry
          </button>
        </div>
      )}

      <Panel
        title="Automations"
        subtitle="Run in the background while KAAL is open — no cloud required"
        actions={
          <button type="button" className="btn primary small" onClick={() => setAdding(true)}>
            <Icon name="plus" size={14} /> New automation
          </button>
        }
        tight
      >
        {loading ? (
          <SkeletonRows count={3} />
        ) : jobs.length === 0 ? (
          <Empty
            title="No automations"
            icon="automations"
            action={
              <button type="button" className="btn small" onClick={() => setAdding(true)}>
                <Icon name="plus" size={13} /> Create first automation
              </button>
            }
          >
            Schedule a cron job or react to an event. Each run records its steps, output and errors.
          </Empty>
        ) : (
          <div>
            {jobs.map((job) => (
              <div className="wf-row" key={job.id}>
                <div className="row between" style={{ gap: 10, flexWrap: 'wrap' }}>
                  <div className="grow" style={{ minWidth: 0 }}>
                    <div className="row" style={{ gap: 8, flexWrap: 'wrap' }}>
                      <span className={`dot ${job.enabled ? '' : 'warn'}`} />
                      <span className="list-title">{job.name}</span>
                      <Badge tone={job.enabled ? 'green' : 'amber'}>
                        {job.enabled ? 'enabled' : 'paused'}
                      </Badge>
                    </div>
                    <div className="list-meta" style={{ marginLeft: 14 }}>
                      next {job.enabled ? formatTime(job.nextRunAt) : 'paused'} · last{' '}
                      {job.lastStatus ?? 'never'}
                    </div>
                  </div>
                  <div className="row" style={{ gap: 8, flexWrap: 'wrap' }}>
                    <Toggle
                      checked={job.enabled}
                      disabled={togglingId === job.id}
                      label={job.enabled ? 'Active' : 'Paused'}
                      onChange={(enabled) => void toggleEnabled(job, enabled)}
                    />
                    <button
                      type="button"
                      className="btn small"
                      disabled={runningId === job.id}
                      onClick={() => void runNow(job)}
                    >
                      <Icon name="play" size={12} /> {runningId === job.id ? 'Running…' : 'Run'}
                    </button>
                    <button
                      type="button"
                      className="btn small ghost"
                      aria-expanded={Boolean(expandedHistory[job.id])}
                      onClick={() => void toggleHistory(job)}
                    >
                      <Icon name="clock" size={12} /> {expandedHistory[job.id] ? 'Hide' : 'History'}
                    </button>
                    <button
                      type="button"
                      className="icon-btn"
                      aria-label={`Delete ${job.name}`}
                      onClick={() => setConfirmDelete(job)}
                    >
                      <Icon name="trash" size={13} />
                    </button>
                  </div>
                </div>
                <div className="wf-chain" style={{ marginLeft: 14 }}>
                  <span className="wf-node trigger mono">
                    <Icon
                      name={
                        job.trigger.type === 'schedule'
                          ? 'clock'
                          : job.trigger.type === 'event'
                            ? 'activity'
                            : 'play'
                      }
                      size={11}
                    />
                    {describe(job)}
                  </span>
                  {job.steps.slice(0, 4).map((s) => (
                    <span key={s.id} style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                      <span className="wf-arrow" aria-hidden="true">→</span>
                      <span className="wf-node mono">
                        <Icon name="mcp" size={11} />
                        {s.tool}
                      </span>
                    </span>
                  ))}
                  {job.steps.length > 4 && (
                    <span className="chip">+{job.steps.length - 4} more</span>
                  )}
                </div>
                {expandedHistory[job.id] && runs[job.id] && (
                  <div className="timeline connected" style={{ marginLeft: 14, marginTop: 6 }}>
                    {runs[job.id]!.length === 0 ? (
                      <span className="hint">No runs recorded.</span>
                    ) : (
                      runs[job.id]!.map((run) => (
                        <div className="tl-item" key={run.id}>
                          <div className={`tl-dot ${run.status === 'succeeded' ? 'ok' : 'fail'}`}>
                            <Icon name={run.status === 'succeeded' ? 'check' : 'x'} size={10} />
                          </div>
                          <div className="grow" style={{ minWidth: 0 }}>
                            <div className="row" style={{ gap: 8, flexWrap: 'wrap' }}>
                              <Badge tone={run.status === 'succeeded' ? 'green' : 'red'}>
                                {run.status}
                              </Badge>
                              <span className="hint">
                                {formatTime(run.startedAt)} → {formatTime(run.finishedAt)}
                              </span>
                            </div>
                            {(run.error ?? run.output) && (
                              <div className="tl-body mono">{run.error ?? run.output}</div>
                            )}
                          </div>
                        </div>
                      ))
                    )}
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </Panel>

      {adding && (
        <Modal
          title="New automation"
          subtitle="Triggers and steps are validated before saving"
          onClose={() => setAdding(false)}
          wide
        >
          <form
            className="stack"
            onSubmit={(event) => {
              event.preventDefault();
              void create();
            }}
          >
            <div className="grid cols-2">
              <Field label="Name">
                <input
                  className="input"
                  data-autofocus
                  value={form.name}
                  onChange={(event) => setForm({ ...form, name: event.target.value })}
                  placeholder="Morning briefing"
                />
              </Field>
              <Field label="Trigger">
                <select
                  className="select"
                  value={form.trigger}
                  onChange={(event) => setForm({ ...form, trigger: event.target.value })}
                >
                  <option value="schedule">Schedule (cron)</option>
                  <option value="event">Event</option>
                  <option value="manual">Manual only</option>
                </select>
              </Field>
            </div>
            {form.trigger === 'schedule' && (
              <Field
                label="Cron expression"
                hint="minute hour day month weekday — e.g. 0 9 * * 1-5"
                error={triggerError}
              >
                <input
                  className="input mono"
                  aria-invalid={Boolean(triggerError)}
                  value={form.cron}
                  onChange={(event) => setForm({ ...form, cron: event.target.value })}
                />
              </Field>
            )}
            {form.trigger === 'event' && (
              <div className="grid cols-2">
                <Field label="Source">
                  <input
                    className="input"
                    aria-invalid={!form.source.trim()}
                    value={form.source}
                    onChange={(event) => setForm({ ...form, source: event.target.value })}
                  />
                </Field>
                <Field label="Event key" error={triggerError}>
                  <input
                    className="input"
                    aria-invalid={!form.key.trim()}
                    value={form.key}
                    onChange={(event) => setForm({ ...form, key: event.target.value })}
                  />
                </Field>
              </div>
            )}
            <Field label="Description">
              <input
                className="input"
                value={form.description}
                onChange={(event) => setForm({ ...form, description: event.target.value })}
              />
            </Field>
            <div className="divider" />
            <div className="grid cols-2">
              <Field label="Step tool">
                <select
                  className="select"
                  value={form.tool}
                  onChange={(event) => setForm({ ...form, tool: event.target.value })}
                >
                  {tools.length === 0 && <option value="memory.search">memory.search</option>}
                  {tools.map((tool) => (
                    <option key={tool.name} value={tool.name}>
                      {tool.name}
                    </option>
                  ))}
                </select>
              </Field>
              <Field label="Arguments (JSON)" error={argsError}>
                <input
                  className="input mono"
                  aria-invalid={Boolean(argsError)}
                  value={form.args}
                  onChange={(event) => setForm({ ...form, args: event.target.value })}
                />
              </Field>
            </div>
            <div className="row end">
              <button type="button" className="btn" onClick={() => setAdding(false)}>
                Cancel
              </button>
              <button type="submit" className="btn primary" disabled={!canCreate}>
                {busy ? 'Saving…' : 'Create'}
              </button>
            </div>
          </form>
        </Modal>
      )}

      {confirmDelete && (
        <ConfirmModal
          title="Delete automation?"
          message={`Permanently delete “${confirmDelete.name}” and stop any scheduled runs?`}
          confirmLabel="Delete"
          danger
          busy={deleting}
          onConfirm={removeConfirmed}
          onClose={() => setConfirmDelete(null)}
        />
      )}
    </div>
  );
}
