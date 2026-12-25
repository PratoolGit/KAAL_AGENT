import { useCallback, useEffect, useRef, useState } from 'react';
import { api, streamChat } from '../api';
import type { AgentRoleRow, ToolRow } from '../types';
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
  const [roles, setRoles] = useState<AgentRoleRow[]>([]);
  const [role, setRole] = useState('research');
  const [objective, setObjective] = useState('');
  const [running, setRunning] = useState(false);
  const [log, setLog] = useState<{ kind: string; text: string }[]>([]);
  const abort = useRef<AbortController | null>(null);

  const load = useCallback(() => {
    void api.get<{ tools: ToolRow[] }>('/tools').then((data) => setTools(data.tools));
    void api
      .get<{ rules: PermissionRow[] }>('/permissions')
      .then((data) => setRules(data.rules))
      .catch(() => setRules([]));
    void api
      .get<{ agents: AgentRoleRow[] }>('/agents')
      .then((data) => setRoles(data.agents))
      .catch(() => setRoles([]));
  }, []);

  const append = (entry: { kind: string; text: string }) =>
    setLog((current) => {
      const last = current[current.length - 1];
      if (last && last.kind === 'text' && entry.kind === 'text') {
        return [...current.slice(0, -1), { kind: 'text', text: last.text + entry.text }];
      }
      return [...current, entry];
    });

  const delegate = async () => {
    if (!objective.trim() || running) return;
    setRunning(true);
    setLog([]);
    const controller = new AbortController();
    abort.current = controller;
    try {
      await streamChat(
        { text: objective, mode: 'execute', agent: role },
        (event) => {
          switch (event.type) {
            case 'delta':
              append({ kind: 'text', text: event.text ?? '' });
              break;
            case 'tool_call':
              append({ kind: 'tool', text: event.name ?? 'tool' });
              break;
            case 'approval':
              append({ kind: 'approval', text: 'Waiting for your approval — see Tasks.' });
              break;
            case 'done':
              append({ kind: 'done', text: event.content ?? 'Completed' });
              break;
            case 'error':
              append({ kind: 'error', text: event.message ?? 'The run failed.' });
              break;
            default:
              break;
          }
        },
        controller.signal,
      );
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setRunning(false);
      abort.current = null;
      await refresh();
    }
  };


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
      <Panel
        title="Specialized agents"
        subtitle="Each agent runs with a scoped tool set, so delegation cannot exceed its remit"
      >
        <div className="grid cols-3" style={{ marginBottom: 14 }}>
          {roles.map((row) => (
            <button
              key={row.id}
              className={`card-select ${role === row.id ? 'active' : ''}`}
              onClick={() => setRole(row.id)}
              aria-pressed={role === row.id}
            >
              <div className="row between">
                <strong>{row.name}</strong>
                <Badge tone={row.writes ? 'amber' : 'green'}>
                  {row.writes ? 'can write' : 'read-only'}
                </Badge>
              </div>
              <div className="list-meta">{row.tagline}</div>
              <div className="list-meta">
                {row.tools.length} tools · {row.maxSteps} steps · {row.categories.join(', ')}
              </div>
            </button>
          ))}
        </div>
        <div className="row" style={{ gap: 8 }}>
          <input
            className="input"
            placeholder={`Give the ${roles.find((r) => r.id === role)?.name ?? 'agent'} an objective…`}
            value={objective}
            onChange={(event) => setObjective(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter' && !event.shiftKey) void delegate();
            }}
            aria-label="Objective for the selected agent"
          />
          {running ? (
            <button className="btn danger" onClick={() => abort.current?.abort()}>
              Stop
            </button>
          ) : (
            <button className="btn primary" onClick={() => void delegate()} disabled={!objective.trim()}>
              Delegate
            </button>
          )}
        </div>
        {log.length > 0 && (
          <div className="agent-log">
            {log.map((entry, index) => (
              <div key={index} className={`agent-log-row ${entry.kind}`}>
                <span className="mono">{entry.kind}</span>
                <span>{entry.text}</span>
              </div>
            ))}
          </div>
        )}
      </Panel>

      <Panel title="Autonomy" subtitle="How much KAAL may do without asking">
        <div className="row" style={{ gap: 14, flexWrap: 'wrap' }}>
          <div className="segmented" role="tablist" aria-label="Autonomy level">
            {[0, 1, 2, 3].map((level) => (
              <button
                key={level}
                type="button"
                role="tab"
                aria-selected={autonomy === level}
                className={`segment ${autonomy === level ? 'active' : ''}`}
                onClick={() => void setAutonomyLevel(level)}
              >
                {['Observe', 'Ask', 'Assist', 'Trusted'][level]}
              </button>
            ))}
          </div>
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
              const currentDecision = rule?.decision ?? 'ask';
              return (
                <tr key={category}>
                  <td className="mono">{category}</td>
                  <td>
                    <Badge
                      tone={
                        currentDecision === 'allow'
                          ? 'green'
                          : currentDecision === 'deny'
                            ? 'red'
                            : 'amber'
                      }
                    >
                      {currentDecision}
                    </Badge>
                  </td>
                  <td>
                    <div className="row" style={{ justifyContent: 'flex-end' }}>
                      <div className="segmented">
                        {['allow', 'ask', 'deny'].map((decision) => (
                          <button
                            key={decision}
                            type="button"
                            className={`segment ${currentDecision === decision ? 'active' : ''}`}
                            onClick={() => void decide(category, decision)}
                          >
                            {decision}
                          </button>
                        ))}
                      </div>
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
