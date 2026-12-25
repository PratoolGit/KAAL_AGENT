import { useCallback, useEffect, useState } from 'react';
import { api } from '../api';
import type { MemoryRow } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Modal, Panel, SearchInput, formatTime } from '../components/ui';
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
      <div className="stat-strip" role="group" aria-label="Filter memories by kind">
        {KINDS.map((name) => (
          <button
            key={name}
            type="button"
            className={`stat-strip-item ${kind === name ? 'active' : ''}`}
            aria-pressed={kind === name}
            onClick={() => setKind(kind === name ? 'all' : name)}
          >
            <span className="stat-strip-label">{name}</span>
            <span className="stat-strip-value">{counts.find((row) => row.kind === name)?.count ?? 0}</span>
          </button>
        ))}
      </div>

      <Panel
        title="Long-term memory"
        subtitle="Stored in SQLite, searched with FTS5, editable at any time"
        actions={
          <div className="row">
            <button className="btn small" onClick={() => void exportAll()}>
              <Icon name="download" size={14} /> Export
            </button>
            <button className="btn primary small" onClick={() => setAdding(true)}>
              <Icon name="plus" size={14} /> Add
            </button>
          </div>
        }
      >
        <div className="row" style={{ marginBottom: 14, gap: 10 }}>
          <SearchInput
            value={query}
            onChange={setQuery}
            placeholder="Search memories…"
            ariaLabel="Search memories"
            className="full"
          />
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
            {visible.map((memory) => {
              const kindTone =
                memory.kind === 'preference'
                  ? 'violet'
                  : memory.kind === 'procedural'
                    ? 'green'
                    : memory.kind === 'episodic'
                      ? 'amber'
                      : memory.kind === 'working'
                        ? 'default'
                        : 'cyan';
              const pct = Math.round(memory.importance * 100);
              return (
                <div className="list-row" key={memory.id}>
                  <div className="grow">
                    <div style={{ fontSize: 13, lineHeight: 1.55, color: 'var(--text-strong)' }}>
                      {memory.content}
                    </div>
                    <div className="list-meta" style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap', marginTop: 4 }}>
                      <span>{formatTime(memory.updatedAt)}</span>
                      <span className="meter-wrap" title={`Importance ${pct}%`}>
                        <span className="meter">
                          <span className="meter-fill" style={{ width: `${pct}%` }} />
                        </span>
                        <span>{pct}%</span>
                      </span>
                      {memory.tags.length > 0 && (
                        <span className="mono">{memory.tags.join(', ')}</span>
                      )}
                    </div>
                  </div>
                  <Badge tone={kindTone}>{memory.kind}</Badge>
                  <div className="row row-actions-hover" style={{ gap: 2 }}>
                    <button
                      className="icon-btn"
                      aria-label="Edit memory"
                      title="Edit memory"
                      onClick={() => setEditing(memory)}
                    >
                      <Icon name="edit" size={13} />
                    </button>
                    <button
                      className="icon-btn"
                      aria-label="Delete memory"
                      title="Delete memory"
                      onClick={() => void remove(memory.id)}
                    >
                      <Icon name="trash" size={13} />
                    </button>
                  </div>
                </div>
              );
            })}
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
                  className="slider"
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
