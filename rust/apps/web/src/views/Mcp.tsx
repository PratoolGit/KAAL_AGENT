import { useCallback, useEffect, useState } from 'react';
import { api } from '../api';
import type { McpRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Field, Modal, Panel } from '../components/ui';
import { Icon } from '../icons';

export function McpView({ notify, refresh }: ViewProps) {
  const [servers, setServers] = useState<McpRow[]>([]);
  const [tools, setTools] = useState<{ name: string; description: string }[]>([]);
  const [adding, setAdding] = useState(false);
  const [form, setForm] = useState({
    name: '',
    transport: 'stdio' as 'stdio' | 'http',
    command: '',
    args: '',
    url: '',
    trusted: true,
  });
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    const data = await api.get<{ servers: McpRow[]; tools: { name: string; description: string }[] }>(
      '/mcp',
    );
    setServers(data.servers);
    setTools(data.tools);
  }, []);

  useEffect(() => {
    void load().catch((error: Error) => notify(error.message, 'error'));
  }, [load, notify]);

  const add = async () => {
    setBusy(true);
    try {
      const result = await api.post<{ tools: number }>('/mcp', {
        name: form.name,
        transport: form.transport,
        command: form.transport === 'stdio' ? form.command : undefined,
        args:
          form.transport === 'stdio'
            ? form.args.split(/\s+/).filter((part) => part.length > 0)
            : undefined,
        url: form.transport === 'http' ? form.url : undefined,
        trusted: form.trusted,
      });
      notify(`Server connected with ${result.tools} tools`);
      setAdding(false);
      setForm({ name: '', transport: 'stdio', command: '', args: '', url: '', trusted: true });
      await load();
      await refresh();
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setBusy(false);
    }
  };

  const action = async (row: McpRow, kind: 'start' | 'stop' | 'reconnect') => {
    try {
      const result = await api.post<{ tools?: number }>(`/mcp/${row.id}/${kind}`);
      notify(
        kind === 'stop'
          ? 'Server stopped'
          : `${kind === 'reconnect' ? 'Reconnected' : 'Started'} with ${result.tools ?? 0} tools`,
      );
      await load();
      await refresh();
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const remove = async (row: McpRow) => {
    try {
      await api.delete(`/mcp/${row.id}`);
      await load();
      await refresh();
      notify('Server removed');
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  return (
    <div className="stack">
      <Panel
        title="MCP servers"
        subtitle="stdio or Streamable HTTP · tools appear in the agent registry"
        actions={
          <button className="btn primary small" onClick={() => setAdding(true)}>
            <Icon name="plus" size={14} /> Add server
          </button>
        }
        tight
      >
        {servers.length === 0 ? (
          <Empty title="No MCP servers" icon="mcp">
            Add a local stdio server or a remote HTTP endpoint. Server executables are optional
            dependencies — KAAL runs without them.
          </Empty>
        ) : (
          <div className="list">
            {servers.map((row) => (
              <div className="list-row" key={row.id}>
                <div className="grow">
                  <div className="list-title">{row.name}</div>
                  <div className="list-meta mono">
                    {row.transport === 'stdio' ? `${row.command} ${row.args.join(' ')}` : row.url}
                  </div>
                </div>
                <Badge tone={row.running ? 'green' : 'amber'}>
                  {row.running ? 'running' : 'stopped'}
                </Badge>
                <Badge tone={row.toolCount > 0 ? 'cyan' : 'amber'}>
                  {row.toolCount} tools
                </Badge>
                <Badge tone={row.trusted ? 'cyan' : 'red'}>
                  {row.trusted ? 'trusted' : 'untrusted'}
                </Badge>
                {row.running ? (
                  <>
                    <button
                      className="btn small"
                      onClick={() => void action(row, 'reconnect')}
                      title="Restart the server and re-discover its tools"
                    >
                      Reconnect
                    </button>
                    <button className="btn small" onClick={() => void action(row, 'stop')}>
                      Stop
                    </button>
                  </>
                ) : (
                  <button className="btn small" onClick={() => void action(row, 'start')}>
                    Start
                  </button>
                )}
                <button className="icon-btn" aria-label="Delete server" onClick={() => void remove(row)}>
                  <Icon name="trash" size={13} />
                </button>
              </div>
            ))}
          </div>
        )}
      </Panel>

      <Panel title="MCP tools" subtitle={`${tools.length} tools exposed through MCP`} tight>
        {tools.length === 0 ? (
          <div className="hint">Tools appear here once a server starts.</div>
        ) : (
          <table className="table">
            <thead>
              <tr>
                <th>Tool</th>
                <th>Description</th>
              </tr>
            </thead>
            <tbody>
              {tools.map((tool) => (
                <tr key={tool.name}>
                  <td className="mono">{tool.name}</td>
                  <td>{tool.description}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Panel>

      <div className="banner info">
        <Icon name="shield" size={16} />
        <span>
          Untrusted servers run tools through the same permission policy as every other tool. Mark a
          server trusted only if you control its code and endpoint.
        </span>
      </div>

      {adding && (
        <Modal
          title="Add MCP server"
          subtitle="Configuration is stored in SQLite; secrets belong in the vault"
          onClose={() => setAdding(false)}
        >
          <div className="stack">
            <Field label="Name">
              <input
                className="input"
                value={form.name}
                onChange={(event) => setForm({ ...form, name: event.target.value })}
                placeholder="filesystem"
              />
            </Field>
            <Field label="Transport">
              <select
                className="select"
                value={form.transport}
                onChange={(event) =>
                  setForm({ ...form, transport: event.target.value as 'stdio' | 'http' })
                }
              >
                <option value="stdio">stdio (local process)</option>
                <option value="http">Streamable HTTP</option>
              </select>
            </Field>
            {form.transport === 'stdio' ? (
              <>
                <Field label="Command">
                  <input
                    className="input"
                    value={form.command}
                    onChange={(event) => setForm({ ...form, command: event.target.value })}
                    placeholder="npx"
                  />
                </Field>
                <Field label="Arguments" hint="Space separated.">
                  <input
                    className="input"
                    value={form.args}
                    onChange={(event) => setForm({ ...form, args: event.target.value })}
                    placeholder="-y @modelcontextprotocol/server-filesystem C:\\Users"
                  />
                </Field>
              </>
            ) : (
              <Field label="URL">
                <input
                  className="input"
                  value={form.url}
                  onChange={(event) => setForm({ ...form, url: event.target.value })}
                  placeholder="https://example.com/mcp"
                />
              </Field>
            )}
            <label className="row">
              <input
                type="checkbox"
                checked={form.trusted}
                onChange={(event) => setForm({ ...form, trusted: event.target.checked })}
              />
              <span className="small muted">Trust this server</span>
            </label>
            <div className="row end">
              <button className="btn" onClick={() => setAdding(false)}>
                Cancel
              </button>
              <button
                className="btn primary"
                disabled={busy || !form.name.trim()}
                onClick={() => void add()}
              >
                {busy ? 'Connecting…' : 'Connect'}
              </button>
            </div>
          </div>
        </Modal>
      )}
    </div>
  );
}
