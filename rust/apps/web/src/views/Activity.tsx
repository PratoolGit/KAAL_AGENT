import { useEffect, useState } from 'react';
import { api } from '../api';
import type { ActivityRow, AuditRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Panel, formatTime } from '../components/ui';
import { Icon } from '../icons';

export function ActivityView({ notify }: ViewProps) {
  const [executions, setExecutions] = useState<ActivityRow[]>([]);
  const [audit, setAudit] = useState<AuditRow[]>([]);
  const [loading, setLoading] = useState(true);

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

  if (loading) {
    return <div className="hint">Loading activity…</div>;
  }

  return (
    <div className="grid cols-2" style={{ alignItems: 'start' }}>
      <Panel title="Tool executions" subtitle="A readable record of what KAAL did and how each action ended" tight>
        {executions.length === 0 ? (
          <Empty title="No executions yet" icon="activity">
            Tool calls made by the agent appear here with timing, arguments and results.
          </Empty>
        ) : (
          <div className="list">
            {executions.map((row) => (
              <div className="list-row" key={row.id}>
                <div className="grow">
                  <div className="list-title">
                    {row.actor} · {row.kind}
                  </div>
                  <div className="list-meta">{row.summary}</div>
                  <div className="list-meta mono">
                    {row.detail?.slice(0, 220) ?? ''}
                  </div>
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

      <Panel title="Security audit" subtitle="Security events and permission decisions recorded by the core" tight>
        {audit.length === 0 ? (
          <Empty title="Audit trail is empty" icon="shield">
            Privileged actions are recorded with their permission category and outcome.
          </Empty>
        ) : (
          <div className="timeline">
            {audit.map((row) => (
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
    </div>
  );
}
