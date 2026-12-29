import { useCallback, useEffect, useMemo, useState } from 'react';
import { api } from '../api';
import type { ActivityRow, AuditRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Panel, SearchInput, SkeletonRows, formatTime } from '../components/ui';
import { Icon } from '../icons';

const SUCCESS_OUTCOMES = new Set(['ok', 'approved', 'allowed', 'success', 'succeeded']);
const FAILURE_OUTCOMES = new Set([
  'denied',
  'denied_by_user',
  'cancelled',
  'stopped',
  'rejected',
  'error',
  'failed',
  'blocked',
]);

function classifyOutcome(outcome: string): 'ok' | 'fail' | 'other' {
  const normalized = outcome.trim().toLowerCase();
  if (SUCCESS_OUTCOMES.has(normalized)) return 'ok';
  if (FAILURE_OUTCOMES.has(normalized)) return 'fail';
  return 'other';
}

export function ActivityView({ notify }: ViewProps) {
  const [executions, setExecutions] = useState<ActivityRow[]>([]);
  const [audit, setAudit] = useState<AuditRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [tab, setTab] = useState<'all' | 'executions' | 'audit'>('all');
  const [query, setQuery] = useState('');
  const [failuresOnly, setFailuresOnly] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const data = await api.get<{ executions: ActivityRow[]; audit: AuditRow[] }>('/activity?limit=150');
      setExecutions(data.executions);
      setAudit(data.audit);
      setLoadError(null);
    } catch (error) {
      const msg = (error as Error).message;
      setLoadError(msg);
      notify(msg, 'error');
    } finally {
      setLoading(false);
    }
  }, [notify]);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    const onStop = () => void load();
    window.addEventListener('kaal:emergency-stop', onStop);
    return () => window.removeEventListener('kaal:emergency-stop', onStop);
  }, [load]);

  const filteredExec = useMemo(() => {
    const q = query.trim().toLowerCase();
    return executions.filter((row) => {
      if (failuresOnly && row.success) return false;
      if (!q) return true;
      return (
        row.summary.toLowerCase().includes(q) ||
        row.actor.toLowerCase().includes(q) ||
        row.kind.toLowerCase().includes(q)
      );
    });
  }, [executions, query, failuresOnly]);

  const filteredAudit = useMemo(() => {
    const q = query.trim().toLowerCase();
    return audit.filter((row) => {
      if (failuresOnly && classifyOutcome(row.outcome) !== 'fail') return false;
      if (!q) return true;
      return (
        row.action.toLowerCase().includes(q) ||
        row.category.toLowerCase().includes(q) ||
        row.outcome.toLowerCase().includes(q) ||
        (row.detail?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [audit, query, failuresOnly]);

  const exportLog = () => {
    const blob = new Blob(
      [JSON.stringify({ executions: filteredExec, audit: filteredAudit, exportedAt: new Date().toISOString() }, null, 2)],
      { type: 'application/json' },
    );
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `kaal-activity-${new Date().toISOString().slice(0, 10)}.json`;
    link.click();
    URL.revokeObjectURL(url);
    notify('Activity log exported');
  };

  if (loading && executions.length === 0 && audit.length === 0 && !loadError) {
    return (
      <Panel title="Activity Center" subtitle="Loading recent executions and audit trail…">
        <SkeletonRows count={5} />
      </Panel>
    );
  }

  const okExec = executions.filter((r) => r.success).length;
  const failTotal =
    executions.filter((r) => !r.success).length +
    audit.filter((r) => classifyOutcome(r.outcome) === 'fail').length;

  return (
    <div className="stack">
      {loadError && (
        <div className="banner error" role="alert">
          <Icon name="alert" size={15} />
          <span className="grow">Could not load activity: {loadError}</span>
          <button type="button" className="btn small" onClick={() => void load()}>
            Retry
          </button>
        </div>
      )}

      <div className="stat-strip cols-4" role="group" aria-label="Activity summary">
        <button
          type="button"
          className={`stat-strip-item ${tab === 'all' && !failuresOnly ? 'active' : ''}`}
          aria-pressed={tab === 'all' && !failuresOnly}
          onClick={() => { setTab('all'); setFailuresOnly(false); }}
        >
          <span className="stat-strip-label">Total runs</span>
          <span className="stat-strip-value">{executions.length}</span>
        </button>
        <button
          type="button"
          className={`stat-strip-item ${tab === 'executions' && !failuresOnly ? 'active' : ''}`}
          aria-pressed={tab === 'executions' && !failuresOnly}
          onClick={() => { setTab('executions'); setFailuresOnly(false); }}
        >
          <span className="stat-strip-label">Succeeded</span>
          <span className="stat-strip-value" style={{ color: okExec > 0 ? 'var(--green)' : undefined }}>{okExec}</span>
        </button>
        <button
          type="button"
          className={`stat-strip-item ${failuresOnly ? 'active' : ''}`}
          aria-pressed={failuresOnly}
          onClick={() => setFailuresOnly((cur) => !cur)}
        >
          <span className="stat-strip-label">Failures</span>
          <span className="stat-strip-value" style={{ color: failTotal > 0 ? 'var(--red)' : undefined }}>{failTotal}</span>
        </button>
        <button
          type="button"
          className={`stat-strip-item ${tab === 'audit' && !failuresOnly ? 'active' : ''}`}
          aria-pressed={tab === 'audit' && !failuresOnly}
          onClick={() => { setTab('audit'); setFailuresOnly(false); }}
        >
          <span className="stat-strip-label">Audit events</span>
          <span className="stat-strip-value">{audit.length}</span>
        </button>
      </div>

      <div className="row between" style={{ flexWrap: 'wrap', gap: 10 }}>
        <div className="row" style={{ gap: 10, flexWrap: 'wrap', flex: 1 }}>
          <SearchInput
            value={query}
            onChange={setQuery}
            placeholder="Search executions & audit…"
            ariaLabel="Search activity"
          />
          <div className="segmented" role="tablist" aria-label="Activity view">
            {(['all', 'executions', 'audit'] as const).map((key) => (
              <button
                key={key}
                type="button"
                role="tab"
                aria-selected={tab === key}
                className={`segment ${tab === key ? 'active' : ''}`}
                onClick={() => setTab(key)}
              >
                {key === 'all' ? 'All' : key === 'executions' ? 'Executions' : 'Security audit'}
              </button>
            ))}
          </div>
        </div>
        <div className="row" style={{ gap: 6, flexWrap: 'wrap' }}>
          <button
            type="button"
            className={`btn small ${failuresOnly ? 'danger' : ''}`}
            aria-pressed={failuresOnly}
            onClick={() => setFailuresOnly((cur) => !cur)}
          >
            {failuresOnly ? 'Showing failures' : 'Failures only'}
          </button>
          <button type="button" className="btn small" onClick={exportLog}>
            <Icon name="download" size={13} /> Export
          </button>
          <button
            type="button"
            className="icon-btn"
            aria-label="Refresh activity"
            title="Refresh"
            onClick={() => void load()}
          >
            <Icon name="refresh" size={14} />
          </button>
        </div>
      </div>

      <div className={`grid ${tab === 'all' ? 'cols-2' : ''}`} style={{ alignItems: 'start' }}>
        {tab !== 'audit' && (
          <Panel
            title="Tool executions"
            subtitle="A readable record of what KAAL did and how each action ended"
            tight
          >
            {filteredExec.length === 0 ? (
              <Empty title="No matching executions" icon="activity">
                Tool calls made by the agent appear here with timing, arguments and results.
              </Empty>
            ) : (
              <div className="list">
                {filteredExec.map((row) => (
                  <div className="list-row" key={row.id}>
                    <div className="grow">
                      <div className="list-title">
                        {row.actor} · {row.kind}
                      </div>
                      <div className="list-meta">{row.summary}</div>
                      {row.detail && (
                        <div className="list-meta mono">{row.detail.slice(0, 220)}</div>
                      )}
                    </div>
                    <Badge tone={row.success ? 'green' : 'red'}>
                      {row.success ? 'ok' : 'failed'}
                    </Badge>
                    <span className="hint">{formatTime(row.createdAt)}</span>
                  </div>
                ))}
              </div>
            )}
          </Panel>
        )}

        {tab !== 'executions' && (
          <Panel
            title="Security audit"
            subtitle="Security events and permission decisions recorded by the core"
            tight
          >
            {filteredAudit.length === 0 ? (
              <Empty title="No matching audit events" icon="shield">
                Privileged actions are recorded with their permission category and outcome.
              </Empty>
            ) : (
              <div className="timeline connected">
                {filteredAudit.map((row) => {
                  const kind = classifyOutcome(row.outcome);
                  const dotClass = kind === 'ok' ? 'ok' : kind === 'fail' ? 'fail' : 'warn';
                  const iconName = kind === 'ok' ? 'check' : kind === 'fail' ? 'x' : 'alert';
                  const badgeTone = kind === 'ok' ? 'green' : kind === 'fail' ? 'red' : 'amber';
                  return (
                    <div className="tl-item" key={row.id}>
                      <div className={`tl-dot ${dotClass}`}>
                        <Icon name={iconName} size={11} />
                      </div>
                      <div className="grow" style={{ minWidth: 0 }}>
                        <div className="row between" style={{ gap: 8 }}>
                          <div className="tl-title">{row.action}</div>
                          <Badge tone={badgeTone}>{row.outcome}</Badge>
                        </div>
                        <div className="tl-body">
                          <span className="chip mono">{row.category}</span>{' '}
                          {row.target ? `target ${row.target} · ` : ''}
                          {row.detail ?? row.outcome}
                          <div className="dim">{formatTime(row.createdAt)}</div>
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </Panel>
        )}
      </div>
    </div>
  );
}
