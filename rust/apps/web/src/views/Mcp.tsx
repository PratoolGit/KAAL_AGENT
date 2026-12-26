import { useCallback, useEffect, useState } from 'react';
import { api } from '../api';
import type { McpRow } from '../types';
import type { ViewProps } from '../App';
import {
  Badge,
  ConfirmModal,
  Empty,
  Field,
  Modal,
  Panel,
  SearchInput,
  SkeletonRows,
  TableWrap,
  Toggle,
} from '../components/ui';
import { Icon } from '../icons';

function isValidHttpUrl(raw: string): boolean {
  try {
    const parsed = new URL(raw);
    return parsed.protocol === 'http:' || parsed.protocol === 'https:';
  } catch {
    return false;
  }
}

export function McpView({ notify, refresh }: ViewProps) {
  const [servers, setServers] = useState<McpRow[]>([]);
  const [tools, setTools] = useState<{ name: string; description: string }[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [busyServerId, setBusyServerId] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<McpRow | null>(null);
  const [deleting, setDeleting] = useState(false);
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
  const [toolQuery, setToolQuery] = useState('');

  const load = useCallback(async () => {
    const data = await api.get<{ servers: McpRow[]; tools: { name: string; description: string }[] }>(
      '/mcp',
    );
    setServers(data.servers);
    setTools(data.tools);
    setLoadError(null);
  }, []);

  useEffect(() => {
    void load()
      .catch((error: Error) => {
        setLoadError(error.message);
        notify(error.message, 'error');
      })
      .finally(() => setLoading(false));
  }, [load, notify]);

  const commandError =
    form.transport === 'stdio' && form.command.length > 0 && !form.command.trim()
      ? 'Command is required.'
      : null;
  const urlError =
    form.transport === 'http' && form.url.trim().length > 0 && !isValidHttpUrl(form.url.trim())
      ? 'Enter a valid http:// or https:// URL.'
      : null;
  const canConnect =
    !busy &&
    form.name.trim().length > 0 &&
    (form.transport === 'stdio'
      ? form.command.trim().length > 0
      : isValidHttpUrl(form.url.trim()));

  const add = async () => {
    if (!canConnect) return;
    setBusy(true);
    try {
      const result = await api.post<{ tools: number }>('/mcp', {
        name: form.name.trim(),
        transport: form.transport,
        command: form.transport === 'stdio' ? form.command.trim() : undefined,
        args:
          form.transport === 'stdio'
            ? form.args.split(/\s+/).filter((part) => part.length > 0)
            : undefined,
        url: form.transport === 'http' ? form.url.trim() : undefined,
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
    setBusyServerId(row.id);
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
    } finally {
      setBusyServerId(null);
    }
  };

  const removeConfirmed = async () => {
    if (!confirmDelete) return;
    setDeleting(true);
    try {
      await api.delete(`/mcp/${confirmDelete.id}`);
      setConfirmDelete(null);
      await load();
      await refresh();
      notify('Server removed');
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setDeleting(false);
    }
  };

  const runningCount = servers.filter((s) => s.running).length;
  const trustedCount = servers.filter((s) => s.trusted).length;
  const visibleTools = tools.filter((t) => {
    const q = toolQuery.trim().toLowerCase();
    return !q || t.name.toLowerCase().includes(q) || t.description.toLowerCase().includes(q);
  });

  return (
    <div className="stack">
      {loadError && (
        <div className="banner error" role="alert">
          <Icon name="alert" size={15} />
          <span className="grow">Could not load MCP servers: {loadError}</span>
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

      <div className="stat-strip cols-4">
        <div className="stat-strip-item" style={{ cursor: 'default' }}>
          <span className="stat-strip-label">Servers</span>
          <span className="stat-strip-value">{servers.length}</span>
        </div>
        <div className="stat-strip-item" style={{ cursor: 'default' }}>
          <span className="stat-strip-label">Running</span>
          <span className="stat-strip-value" style={{ color: runningCount > 0 ? 'var(--green)' : undefined }}>
            {runningCount}
          </span>
        </div>
        <div className="stat-strip-item" style={{ cursor: 'default' }}>
          <span className="stat-strip-label">Tools</span>
          <span className="stat-strip-value">{tools.length}</span>
        </div>
        <div className="stat-strip-item" style={{ cursor: 'default' }}>
          <span className="stat-strip-label">Trusted</span>
          <span className="stat-strip-value">{trustedCount}</span>
        </div>
      </div>

      <Panel
        title="MCP servers"
        subtitle="stdio or Streamable HTTP · tools appear automatically in the agent registry"
        actions={
          <button type="button" className="btn primary small" onClick={() => setAdding(true)}>
            <Icon name="plus" size={14} /> Add server
          </button>
        }
        tight
      >
        {loading ? (
          <SkeletonRows count={3} />
        ) : servers.length === 0 ? (
          <Empty
            title="No MCP servers"
            icon="mcp"
            action={
              <button type="button" className="btn small" onClick={() => setAdding(true)}>
                <Icon name="plus" size={13} /> Add first server
              </button>
            }
          >
            Add a local stdio server or a remote HTTP endpoint. Server executables are optional
            dependencies — KAAL runs without them.
          </Empty>
        ) : (
          <div className="list">
            {servers.map((row) => {
              const rowBusy = busyServerId === row.id;
              return (
                <div className="list-row" key={row.id} style={{ flexWrap: 'wrap' }}>
                  <span className={`dot ${row.running ? '' : 'off'}`} />
                  <div className="grow" style={{ minWidth: 160 }}>
                    <div className="list-title">{row.name}</div>
                    <div className="list-meta mono truncate">
                      {row.transport === 'stdio' ? `${row.command} ${row.args.join(' ')}` : row.url}
                    </div>
                  </div>
                  <Badge tone={row.running ? 'green' : 'amber'}>
                    {row.running ? 'running' : 'stopped'}
                  </Badge>
                  <Badge tone={row.toolCount > 0 ? 'cyan' : 'default'}>
                    {row.toolCount} tools
                  </Badge>
                  <Badge tone={row.trusted ? 'cyan' : 'red'}>
                    {row.trusted ? 'trusted' : 'untrusted'}
                  </Badge>
                  {row.running ? (
                    <>
                      <button
                        type="button"
                        className="btn small"
                        disabled={rowBusy}
                        onClick={() => void action(row, 'reconnect')}
                        title="Restart the server and re-discover its tools"
                      >
                        {rowBusy ? 'Working…' : 'Reconnect'}
                      </button>
                      <button
                        type="button"
                        className="btn small"
                        disabled={rowBusy}
                        onClick={() => void action(row, 'stop')}
                      >
                        Stop
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      className="btn small"
                      disabled={rowBusy}
                      onClick={() => void action(row, 'start')}
                    >
                      {rowBusy ? 'Starting…' : 'Start'}
                    </button>
                  )}
                  <button
                    type="button"
                    className="icon-btn"
                    aria-label={`Delete ${row.name}`}
                    disabled={rowBusy}
                    onClick={() => setConfirmDelete(row)}
                  >
                    <Icon name="trash" size={13} />
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </Panel>

      <Panel
        title="MCP tools"
        subtitle={`${visibleTools.length} of ${tools.length} tools exposed through MCP`}
        actions={
          tools.length > 0 ? (
            <SearchInput
              value={toolQuery}
              onChange={setToolQuery}
              placeholder="Search MCP tools…"
              ariaLabel="Search MCP tools"
            />
          ) : undefined
        }
        tight
      >
        {visibleTools.length === 0 ? (
          <Empty
            title={tools.length === 0 ? 'No tools discovered yet' : 'No matching MCP tools'}
            icon="terminal"
            action={
              toolQuery && (
                <button type="button" className="btn small" onClick={() => setToolQuery('')}>
                  Clear search
                </button>
              )
            }
          >
            {tools.length === 0
              ? 'Tools appear here automatically once an MCP server connects.'
              : 'Try clearing the search query.'}
          </Empty>
        ) : (
          <TableWrap label="MCP tools">
            <table className="table">
              <thead>
                <tr>
                  <th scope="col">Tool</th>
                  <th scope="col">Description</th>
                </tr>
              </thead>
              <tbody>
                {visibleTools.map((tool) => (
                  <tr key={tool.name}>
                    <td className="mono">{tool.name}</td>
                    <td>{tool.description}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </TableWrap>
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
          <form
            className="stack"
            onSubmit={(event) => {
              event.preventDefault();
              void add();
            }}
          >
            <Field label="Name">
              <input
                className="input"
                data-autofocus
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
                <Field label="Command" error={commandError}>
                  <input
                    className="input"
                    aria-invalid={Boolean(commandError)}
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
                    placeholder="-y @modelcontextprotocol/server-filesystem C:\Users"
                  />
                </Field>
              </>
            ) : (
              <Field label="URL" error={urlError}>
                <input
                  className="input"
                  aria-invalid={Boolean(urlError)}
                  value={form.url}
                  onChange={(event) => setForm({ ...form, url: event.target.value })}
                  placeholder="https://example.com/mcp"
                />
              </Field>
            )}
            <Toggle
              checked={form.trusted}
              onChange={(checked) => setForm({ ...form, trusted: checked })}
              label="Trust this server"
            />
            <div className="row end">
              <button type="button" className="btn" onClick={() => setAdding(false)}>
                Cancel
              </button>
              <button type="submit" className="btn primary" disabled={!canConnect}>
                {busy ? 'Connecting…' : 'Connect'}
              </button>
            </div>
          </form>
        </Modal>
      )}

      {confirmDelete && (
        <ConfirmModal
          title="Remove MCP server?"
          message={`Remove “${confirmDelete.name}” and disconnect its tools from KAAL?`}
          confirmLabel="Remove"
          danger
          busy={deleting}
          onConfirm={removeConfirmed}
          onClose={() => setConfirmDelete(null)}
        />
      )}
    </div>
  );
}
