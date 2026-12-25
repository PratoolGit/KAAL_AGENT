import { useEffect, useMemo, useState } from 'react';
import { api } from '../api';
import type { ActivityRow, AuditRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Panel, SearchInput, SkeletonRows, formatTime } from '../components/ui';
import { Icon } from '../icons';

export function ActivityView({ notify }: ViewProps) {
  const [executions, setExecutions] = useState<ActivityRow[]>([]);
  const [audit, setAudit] = useState<AuditRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [tab, setTab] = useState<'all' | 'executions' | 'audit'>('all');
  const [query, setQuery] = useState('');
  const [failuresOnly, setFailuresOnly] = useState(false);

  useEffect(() => {
    void api
      .get<{ executions: ActivityRow[]; audit: AuditRow[] }>('/activity?limit=150')
      .then((data) => {
        setExecutions(data.executions);
        setAudit(data.audit);
      })
      .catch((error: Error) => notify(error.message, 'error'))
      .finally(() => setLoading(false));
  }, [notify]);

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
      if (failuresOnly && row.outcome === 'ok') return false;
      if (!q) return true;
      return (
        row.action.toLowerCase().includes(q) ||
        row.category.toLowerCase().includes(q) ||
        (row.detail?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [audit, query, failuresOnly]);

  if (loading) {
    return (
      <Panel title="Activity Center" subtitle="Loading recent executions and audit trail…">
        <SkeletonRows count={5} />
      </Panel>
    );
  }

  const okExec = executions.filter((r) => r.success).length;
  const failExec = executions.length - okExec;

  return (
    <div className="stack">
      <div className="stat-strip" style={{ gridTemplateColumns: 'repeat(4, minmax(0, 1fr))' }} role="group" aria-label="Activity summary">
        <button
          type="button"
          className={`stat-strip-item ${tab === 'all' && !failuresOnly ? 'active' : ''}`}
          onClick={() => { setTab('all'); setFailuresOnly(false); }}
        >
          <span className="stat-strip-label">Total runs</span>
          <span className="stat-strip-value">{executions.length}</span>
        </button>
        <button
          type="button"
          className={`stat-strip-item ${tab === 'executions' && !failuresOnly ? 'active' : ''}`}
          onClick={() => { setTab('executions'); setFailuresOnly(false); }}
        >
          <span className="stat-strip-label">Succeeded</span>
          <span className="stat-strip-value" style={{ color: okExec > 0 ? 'var(--green)' : undefined }}>{okExec}</span>
        </button>
        <button
          type="button"
          className={`stat-strip-item ${failuresOnly ? 'active' : ''}`}
          onClick={() => setFailuresOnly((cur) => !cur)}
        >
          <span className="stat-strip-label">Failed</span>
          <span className="stat-strip-value" style={{ color: failExec > 0 ? 'var(--red)' : undefined }}>{failExec}</span>
        </button>
        <button
          type="button"
          className={`stat-strip-item ${tab === 'audit' && !failuresOnly ? 'active' : ''}`}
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
        <button
          type="button"
          className={`btn small ${failuresOnly ? 'danger' : ''}`}
          onClick={() => setFailuresOnly((cur) => !cur)}
        >
          {failuresOnly ? 'Showing failures' : 'Failures only'}
        </button>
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
                {filteredAudit.map((row) => (
                  <div className="tl-item" key={row.id}>
                    <div className={`tl-dot ${row.outcome === 'ok' ? 'ok' : 'fail'}`}>
                      <Icon name={row.outcome === 'ok' ? 'check' : 'x'} size={11} />
                    </div>
                    <div>
                      <div className="tl-title">{row.action}</div>
                      <div className="tl-body">
                        <span className="chip mono">{row.category}</span>{' '}
                        {row.target ? `target ${row.target} · ` : ''}
                        {row.detail ?? row.outcome}
                        <div className="dim">{formatTime(row.createdAt)}</div>
                      </div>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </Panel>
        )}
      </div>
    </div>
  );
}
