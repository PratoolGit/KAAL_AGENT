import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, streamChat } from '../api';
import type { AgentRoleRow, ToolRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Panel, SearchInput, TableWrap, riskTone } from '../components/ui';
import { Icon } from '../icons';

interface PermissionRow {
  id: string;
  category: string;
  pattern: string;
  decision: string;
  note: string | null;
}

const CATEGORIES: { key: string; label: string }[] = [
  { key: 'read_only', label: 'Read only' },
  { key: 'screenshot', label: 'Screenshot' },
  { key: 'file_modify', label: 'File modify' },
  { key: 'app_launch', label: 'App launch' },
  { key: 'input_control', label: 'Input control' },
  { key: 'shell', label: 'Shell' },
  { key: 'network', label: 'Network' },
  { key: 'browser', label: 'Browser' },
  { key: 'mcp', label: 'MCP' },
  { key: 'voice', label: 'Voice' },
  { key: 'secret_access', label: 'Secret access' },
  { key: 'admin', label: 'Admin' },
];

const AUTONOMY_LABELS = ['Observe', 'Ask', 'Assist', 'Trusted'];

const ROLE_ICON: Record<string, string> = {
  research: 'globe',
  coder: 'terminal',
  coding: 'terminal',
  planner: 'layers',
  writer: 'edit',
  automation: 'automations',
  analyst: 'database',
};

export function AgentsView({ boot, refresh, notify, navigate }: ViewProps) {
  const [tools, setTools] = useState<ToolRow[]>([]);
  const [rules, setRules] = useState<PermissionRow[]>([]);
  const [autonomy, setAutonomy] = useState(boot.settings.autonomyLevel);
  const [roles, setRoles] = useState<AgentRoleRow[]>([]);
  const [role, setRole] = useState('research');
  const [objective, setObjective] = useState('');
  const [running, setRunning] = useState(false);
  const [log, setLog] = useState<{ kind: string; text: string }[]>([]);
  const [toolQuery, setToolQuery] = useState('');
  const [riskFilter, setRiskFilter] = useState<'all' | 'low' | 'medium' | 'high'>('all');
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
              append({ kind: 'approval', text: 'Waiting for your approval — open Tasks to review.' });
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
      notify(`Autonomy set to ${AUTONOMY_LABELS[level] ?? level} (${level}/3)`);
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

  const gatedCount = useMemo(() => tools.filter((t) => t.requiresApproval).length, [tools]);
  const visibleTools = useMemo(() => {
    const q = toolQuery.trim().toLowerCase();
    return tools.filter((tool) => {
      if (riskFilter !== 'all') {
        const normalized = tool.risk === 'critical' ? 'high' : tool.risk;
        if (normalized !== riskFilter) return false;
      }
      if (!q) return true;
      return (
        tool.name.toLowerCase().includes(q) ||
        tool.description.toLowerCase().includes(q) ||
        tool.category.toLowerCase().includes(q)
      );
    });
  }, [tools, toolQuery, riskFilter]);

  return (
    <div className="stack">
      <div className="stat-strip cols-4">
        <div className="stat-strip-item" style={{ cursor: 'default' }}>
          <span className="stat-strip-label">Agents</span>
          <span className="stat-strip-value">{roles.length}</span>
        </div>
        <div className="stat-strip-item" style={{ cursor: 'default' }}>
          <span className="stat-strip-label">Total tools</span>
          <span className="stat-strip-value">{tools.length}</span>
        </div>
        <div className="stat-strip-item" style={{ cursor: 'default' }}>
          <span className="stat-strip-label">Approval-gated</span>
          <span className="stat-strip-value" style={{ color: gatedCount > 0 ? 'var(--amber)' : undefined }}>
            {gatedCount}
          </span>
        </div>
        <div className="stat-strip-item" style={{ cursor: 'default' }}>
          <span className="stat-strip-label">Autonomy</span>
          <span className="stat-strip-value" style={{ fontSize: 14 }}>
            {AUTONOMY_LABELS[autonomy] ?? `Level ${autonomy}`}
          </span>
        </div>
      </div>

      <Panel
        title="Specialized agents"
        subtitle="Each role runs with a scoped tool set, so delegation never exceeds its remit"
        actions={
          <button className="btn small ghost" onClick={() => navigate('tasks')}>
            <Icon name="tasks" size={13} /> View runs
          </button>
        }
      >
        {roles.length === 0 ? (
          <Empty title="No specialized agents loaded" icon="agents">
            Start the local core to load built-in agent roles.
          </Empty>
        ) : (
          <div className="grid cols-3" style={{ marginBottom: 14, gap: 10 }}>
            {roles.map((row) => (
              <button
                key={row.id}
                type="button"
                className={`card-select ${role === row.id ? 'active' : ''}`}
                onClick={() => setRole(row.id)}
                aria-pressed={role === row.id}
              >
                <div className="row between" style={{ marginBottom: 6 }}>
                  <div className="row" style={{ gap: 8 }}>
                    <span className="icon-tile" style={{ width: 26, height: 26 }}>
                      <Icon name={ROLE_ICON[row.id] ?? 'agents'} size={13} />
                    </span>
                    <strong style={{ fontSize: 13 }}>{row.name}</strong>
                  </div>
                  <Badge tone={row.writes ? 'amber' : 'green'}>
                    {row.writes ? 'write' : 'read-only'}
                  </Badge>
                </div>
                <div className="list-meta" style={{ marginBottom: 6 }}>{row.tagline}</div>
                <div className="row" style={{ gap: 5, flexWrap: 'wrap' }}>
                  <span className="chip">{row.tools.length} tools</span>
                  <span className="chip">{row.maxSteps} max steps</span>
                </div>
              </button>
            ))}
          </div>
        )}
        <div className="row" style={{ gap: 8 }}>
          <input
            className="input"
            placeholder={`Delegate an objective to ${roles.find((r) => r.id === role)?.name ?? 'agent'}…`}
            value={objective}
            onChange={(event) => setObjective(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter' && !event.shiftKey) void delegate();
            }}
            aria-label="Objective for the selected agent"
          />
          {running ? (
            <button className="btn danger" onClick={() => abort.current?.abort()}>
              <Icon name="stop" size={13} /> Stop
            </button>
          ) : (
            <button className="btn primary" onClick={() => void delegate()} disabled={!objective.trim()}>
              <Icon name="play" size={13} /> Delegate
            </button>
          )}
        </div>
        {log.length > 0 && (
          <div className="agent-log">
            {log.map((entry, index) => (
              <div key={index} className={`agent-log-row ${entry.kind}`}>
                <Badge
                  tone={
                    entry.kind === 'error'
                      ? 'red'
                      : entry.kind === 'approval'
                        ? 'amber'
                        : entry.kind === 'done'
                          ? 'green'
                          : entry.kind === 'tool'
                            ? 'cyan'
                            : 'default'
                  }
                >
                  {entry.kind}
                </Badge>
                <span className="grow" style={{ whiteSpace: 'pre-wrap' }}>{entry.text}</span>
              </div>
            ))}
          </div>
        )}
      </Panel>

      <Panel title="Autonomy" subtitle="How much KAAL may execute without asking for confirmation">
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
                {AUTONOMY_LABELS[level]}
              </button>
            ))}
          </div>
          <span className="hint">
            Observe never acts · Ask approves each tool · Assist allows read-only work · Trusted runs
            approved categories unattended.
          </span>
        </div>
      </Panel>

      <Panel
        title="Permission rules"
        subtitle="Per-category decisions enforced in the Rust core. Runtime changes apply immediately in memory and reset on restart."
        tight
      >
        <TableWrap label="Permission rules">
          <table className="table">
            <thead>
              <tr>
                <th scope="col">Category</th>
                <th scope="col">Decision</th>
                <th scope="col" style={{ textAlign: 'right' }}>Policy</th>
              </tr>
            </thead>
            <tbody>
              {CATEGORIES.map(({ key: category, label }) => {
                const rule = rules.find((row) => row.category === category && row.pattern === '*');
                const currentDecision = rule?.decision ?? 'ask';
                return (
                  <tr key={category}>
                    <td>
                      <div className="list-title">{label}</div>
                      <div className="list-meta mono">{category}</div>
                    </td>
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
                        <div className="segmented" role="group" aria-label={`Policy for ${label}`}>
                          {['allow', 'ask', 'deny'].map((decision) => (
                            <button
                              key={decision}
                              type="button"
                              aria-pressed={currentDecision === decision}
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
        </TableWrap>
      </Panel>

      <Panel
        title="Tool registry"
        subtitle={`${visibleTools.length} of ${tools.length} tools shown`}
        actions={
          <div className="row" style={{ gap: 8, flexWrap: 'wrap' }}>
            <SearchInput
              value={toolQuery}
              onChange={setToolQuery}
              placeholder="Search tools…"
              ariaLabel="Search tools"
            />
            <div className="segmented" role="tablist" aria-label="Filter tools by risk">
              {(['all', 'low', 'medium', 'high'] as const).map((level) => (
                <button
                  key={level}
                  type="button"
                  role="tab"
                  aria-selected={riskFilter === level}
                  className={`segment ${riskFilter === level ? 'active' : ''}`}
                  onClick={() => setRiskFilter(level)}
                >
                  {level.charAt(0).toUpperCase() + level.slice(1)}
                </button>
              ))}
            </div>
          </div>
        }
        tight
      >
        {visibleTools.length === 0 ? (
          <Empty
            title="No matching tools"
            icon="terminal"
            action={
              (toolQuery || riskFilter !== 'all') && (
                <button
                  type="button"
                  className="btn small"
                  onClick={() => {
                    setToolQuery('');
                    setRiskFilter('all');
                  }}
                >
                  Clear filters
                </button>
              )
            }
          />
        ) : (
          <TableWrap label="Tool registry">
            <table className="table">
              <thead>
                <tr>
                  <th scope="col">Tool</th>
                  <th scope="col">Category</th>
                  <th scope="col">Risk</th>
                  <th scope="col">Source</th>
                  <th scope="col">Approval</th>
                </tr>
              </thead>
              <tbody>
                {visibleTools.map((tool) => (
                  <tr key={tool.name}>
                    <td>
                      <div className="list-title mono">{tool.name}</div>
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
          </TableWrap>
        )}
      </Panel>
    </div>
  );
}
