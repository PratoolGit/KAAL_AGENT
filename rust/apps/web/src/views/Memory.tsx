import { useCallback, useEffect, useState } from 'react';
import { api } from '../api';
import type { MemoryRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Modal, Panel, formatTime } from '../components/ui';
import { Icon } from '../icons';

const KINDS = ['working', 'episodic', 'semantic', 'preference', 'procedural'];

export function MemoryView({ notify }: ViewProps) {
  const [memories, setMemories] = useState<MemoryRow[]>([]);
  const [counts, setCounts] = useState<{ kind: string; count: number }[]>([]);
  const [query, setQuery] = useState('');
  const [kind, setKind] = useState('all');
  const [adding, setAdding] = useState(false);
  const [draft, setDraft] = useState({ content: '', kind: 'semantic', importance: 0.6 });
  const [editing, setEditing] = useState<MemoryRow | null>(null);

  const load = useCallback(async () => {
    const params = new URLSearchParams({ limit: '200' });
    if (query.trim()) params.set('query', query.trim());
    const data = await api.get<{ memories: MemoryRow[]; counts: { kind: string; count: number }[] }>(
      `/memory?${params.toString()}`,
    );
    setMemories(data.memories);
    setCounts(data.counts);
  }, [query]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void load().catch((error: Error) => notify(error.message, 'error'));
    }, 180);
    return () => window.clearTimeout(timer);
  }, [load, notify]);

  const visible = kind === 'all' ? memories : memories.filter((item) => item.kind === kind);

  const save = async () => {
    try {
      if (editing) {
        await api.patch(`/memory/${editing.id}`, {
          content: editing.content,
          importance: editing.importance,
          kind: editing.kind,
        });
        notify('Memory updated');
      } else {
        await api.post('/memory', draft);
        notify('Memory added');
      }
      setAdding(false);
      setEditing(null);
      setDraft({ content: '', kind: 'semantic', importance: 0.6 });
      await load();
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const remove = async (id: string) => {
    try {
      await api.delete(`/memory/${id}`);
      await load();
      notify('Memory deleted');
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const exportAll = async () => {
    try {
      const data = await api.get<{ memories: MemoryRow[]; exportedAt: string }>('/memory/export');
      const blob = new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const link = document.createElement('a');
      link.href = url;
      link.download = `kaal-memory-${data.exportedAt.slice(0, 10)}.json`;
      link.click();
      URL.revokeObjectURL(url);
      notify('Memory exported');
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  return (
    <div className="stack">
      <div className="grid cols-5">
        {KINDS.map((name) => (
          <button
            key={name}
            className={`stat ${kind === name ? 'primary' : ''}`}
            style={{
              textAlign: 'left',
              cursor: 'pointer',
              borderColor: kind === name ? 'rgba(139,92,246,.5)' : undefined,
            }}
            onClick={() => setKind(kind === name ? 'all' : name)}
          >
            <div className="stat-value">{counts.find((row) => row.kind === name)?.count ?? 0}</div>
            <div className="stat-label">{name}</div>
            <div className="stat-hint">{kind === name ? 'filtering' : 'click to filter'}</div>
          </button>
        ))}
      </div>

      <Panel
        title="Long-term memory"
        subtitle="Stored in SQLite, searched with FTS5, editable at any time"
        actions={
          <div className="row">
            <button className="btn small" onClick={() => void exportAll()}>
              <Icon name="upload" size={14} /> Export
            </button>
            <button className="btn primary small" onClick={() => setAdding(true)}>
              <Icon name="plus" size={14} /> Add
            </button>
          </div>
        }
      >
        <div className="row" style={{ marginBottom: 14 }}>
          <div style={{ flex: 1, position: 'relative' }}>
            <span style={{ position: 'absolute', left: 11, top: 10, color: 'var(--dim)' }}>
              <Icon name="search" size={15} />
            </span>
            <input
              className="input"
              placeholder="Search memories…"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              style={{ paddingLeft: 34 }}
            />
          </div>
          <select className="select" style={{ width: 160 }} value={kind} onChange={(event) => setKind(event.target.value)}>
            <option value="all">All kinds</option>
            {KINDS.map((name) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </select>
        </div>

        {visible.length === 0 ? (
          <Empty title="No memories match" icon="memory">
            KAAL extracts durable facts from conversations automatically. You can also add or edit
            memories by hand.
          </Empty>
        ) : (
          <div className="list">
            {visible.map((memory) => (
              <div className="list-row" key={memory.id}>
                <div className="grow">
                  <div style={{ fontSize: 13, lineHeight: 1.55 }}>{memory.content}</div>
                  <div className="list-meta">
                    {formatTime(memory.updatedAt)} · importance {(memory.importance * 100).toFixed(0)}%
                    {memory.tags.length > 0 && ` · ${memory.tags.join(', ')}`}
                  </div>
                </div>
                <Badge tone="cyan">{memory.kind}</Badge>
                <button
                  className="icon-btn"
                  aria-label="Edit memory"
                  onClick={() => setEditing(memory)}
                >
                  <Icon name="settings" size={13} />
                </button>
                <button
                  className="icon-btn"
                  aria-label="Delete memory"
                  onClick={() => void remove(memory.id)}
                >
                  <Icon name="trash" size={13} />
                </button>
              </div>
            ))}
          </div>
        )}
      </Panel>

      {(adding || editing) && (
        <Modal
          title={editing ? 'Edit memory' : 'Add memory'}
          subtitle="Memories are injected into prompts only when relevant"
          onClose={() => {
            setAdding(false);
            setEditing(null);
          }}
        >
          <div className="stack">
            <label className="field">
              <span>Content</span>
              <textarea
                className="textarea"
                value={editing ? editing.content : draft.content}
                onChange={(event) =>
                  editing
                    ? setEditing({ ...editing, content: event.target.value })
                    : setDraft({ ...draft, content: event.target.value })
                }
              />
            </label>
            <div className="grid cols-2">
              <label className="field">
                <span>Kind</span>
                <select
                  className="select"
                  value={editing ? editing.kind : draft.kind}
                  onChange={(event) =>
                    editing
                      ? setEditing({ ...editing, kind: event.target.value })
                      : setDraft({ ...draft, kind: event.target.value })
                  }
                >
                  {KINDS.map((name) => (
                    <option key={name} value={name}>
                      {name}
                    </option>
                  ))}
                </select>
              </label>
              <label className="field">
                <span>Importance ({(editing ? editing.importance : draft.importance).toFixed(2)})</span>
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.05}
                  value={editing ? editing.importance : draft.importance}
                  onChange={(event) =>
                    editing
                      ? setEditing({ ...editing, importance: Number(event.target.value) })
                      : setDraft({ ...draft, importance: Number(event.target.value) })
                  }
                />
              </label>
            </div>
            <div className="row end">
              <button
                className="btn"
                onClick={() => {
                  setAdding(false);
                  setEditing(null);
                }}
              >
                Cancel
              </button>
              <button className="btn primary" onClick={() => void save()}>
                Save
              </button>
            </div>
          </div>
        </Modal>
      )}
    </div>
  );
}
