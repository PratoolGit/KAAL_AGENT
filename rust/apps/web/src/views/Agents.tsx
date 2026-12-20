import { useCallback, useEffect, useState } from 'react';
import { api } from '../api';
import type { ToolRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, Panel, riskTone } from '../components/ui';

interface PermissionRow {
  id: string;
  category: string;
  pattern: string;
  decision: string;
  note: string | null;
}

const CATEGORIES = [
  'screenshot',
  'read_only',
  'file_modify',
  'app_launch',
  'input_control',
  'admin',
];

export function AgentsView({ boot, refresh, notify }: ViewProps) {
  const [tools, setTools] = useState<ToolRow[]>([]);
  const [rules, setRules] = useState<PermissionRow[]>([]);
  const [autonomy, setAutonomy] = useState(boot.settings.autonomyLevel);

  const load = useCallback(() => {
    void api.get<{ tools: ToolRow[] }>('/tools').then((data) => setTools(data.tools));
    void api
      .get<{ rules: PermissionRow[] }>('/permissions')
      .then((data) => setRules(data.rules))
      .catch(() => setRules([]));
  }, []);

  useEffect(load, [load]);

  const setAutonomyLevel = async (level: number) => {
    setAutonomy(level);
    try {
      await api.patch('/settings', { autonomyLevel: level });
      await refresh();
      notify(`Autonomy set to ${level}/3`);
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const decide = async (category: string, decision: string) => {
    try {
      await api.post('/permissions', { category, decision, pattern: '*' });
      load();
      notify(`${category} → ${decision}`);
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  return (
    <div className="stack">
      <Panel title="Autonomy" subtitle="How much KAAL may do without asking">
        <div className="row" style={{ gap: 14 }}>
          {[0, 1, 2, 3].map((level) => (
            <button
              key={level}
              className={`btn ${autonomy === level ? 'primary' : ''}`}
              onClick={() => void setAutonomyLevel(level)}
            >
              {['Observe', 'Ask', 'Assist', 'Trusted'][level]}
            </button>
          ))}
          <span className="hint">
            Observe never acts · Ask approves each tool · Assist allows read-only work · Trusted runs
            approved categories unattended.
          </span>
        </div>
      </Panel>

      <Panel title="Permission rules" subtitle="Per-category decisions, enforced in Rust" tight>
        <table className="table">
          <thead>
            <tr>
              <th>Category</th>
              <th>Decision</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {CATEGORIES.map((category) => {
              const rule = rules.find((row) => row.category === category && row.pattern === '*');
              return (
                <tr key={category}>
                  <td className="mono">{category}</td>
                  <td>
                    <Badge
                      tone={
                        rule?.decision === 'allow'
                          ? 'green'
                          : rule?.decision === 'deny'
                            ? 'red'
                            : 'amber'
                      }
                    >
                      {rule?.decision ?? 'ask'}
                    </Badge>
                  </td>
                  <td>
                    <div className="row" style={{ justifyContent: 'flex-end', gap: 6 }}>
                      {['allow', 'ask', 'deny'].map((decision) => (
                        <button
                          key={decision}
                          className="btn small"
                          onClick={() => void decide(category, decision)}
                        >
                          {decision}
                        </button>
                      ))}
                    </div>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </Panel>

      <Panel title="Tool registry" subtitle={`${tools.length} tools available to the agent`} tight>
        <table className="table">
          <thead>
            <tr>
              <th>Tool</th>
              <th>Category</th>
              <th>Risk</th>
              <th>Source</th>
              <th>Approval</th>
            </tr>
          </thead>
          <tbody>
            {tools.map((tool) => (
              <tr key={tool.name}>
                <td>
                  <div className="list-title">{tool.name}</div>
                  <div className="list-meta">{tool.description}</div>
                </td>
                <td className="mono">{tool.category}</td>
                <td>
                  <Badge tone={riskTone(tool.risk)}>{tool.risk}</Badge>
                </td>
                <td className="mono">{String(tool.source)}</td>
                <td>
                  <Badge tone={tool.requiresApproval ? 'amber' : 'green'}>
                    {tool.requiresApproval ? 'approval' : 'automatic'}
                  </Badge>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
    </div>
  );
}
