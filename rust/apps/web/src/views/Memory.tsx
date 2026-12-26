import { useCallback, useEffect, useState } from 'react';
import { api } from '../api';
import type { MemoryRow } from '../types';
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
  formatTime,
} from '../components/ui';
import { Icon } from '../icons';

const KINDS = ['working', 'episodic', 'semantic', 'preference', 'procedural'];

function parseTags(raw: string): string[] {
  return raw
    .split(',')
    .map((tag) => tag.trim())
    .filter((tag) => tag.length > 0);
}

export function MemoryView({ notify, refresh }: ViewProps) {
  const [memories, setMemories] = useState<MemoryRow[]>([]);
  const [counts, setCounts] = useState<{ kind: string; count: number }[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [kind, setKind] = useState('all');
  const [adding, setAdding] = useState(false);
  const [draft, setDraft] = useState({ content: '', kind: 'semantic', importance: 0.6, tagsText: '' });
  const [editing, setEditing] = useState<(MemoryRow & { tagsText: string }) | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<MemoryRow | null>(null);
  const [deleting, setDeleting] = useState(false);

  const load = useCallback(async () => {
    const params = new URLSearchParams({ limit: '200' });
    if (query.trim()) params.set('query', query.trim());
    const data = await api.get<{ memories: MemoryRow[]; counts: { kind: string; count: number }[] }>(
      `/memory?${params.toString()}`,
    );
    setMemories(data.memories);
    setCounts(data.counts);
    setLoadError(null);
  }, [query]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void load()
        .catch((error: Error) => {
          setLoadError(error.message);
          notify(error.message, 'error');
        })
        .finally(() => setLoading(false));
    }, 180);
    return () => window.clearTimeout(timer);
  }, [load, notify]);

  const visible = kind === 'all' ? memories : memories.filter((item) => item.kind === kind);
  const currentContent = editing ? editing.content : draft.content;
  const contentInvalid = currentContent.trim().length === 0;

  const save = async () => {
    if (contentInvalid) return;
    setSaving(true);
    try {
      if (editing) {
        await api.patch(`/memory/${editing.id}`, {
          content: editing.content.trim(),
          importance: editing.importance,
          kind: editing.kind,
          tags: parseTags(editing.tagsText),
        });
        notify('Memory updated');
      } else {
        await api.post('/memory', {
          content: draft.content.trim(),
          kind: draft.kind,
          importance: draft.importance,
          tags: parseTags(draft.tagsText),
        });
        notify('Memory added');
      }
      setAdding(false);
      setEditing(null);
      setDraft({ content: '', kind: 'semantic', importance: 0.6, tagsText: '' });
      await load();
      await refresh();
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setSaving(false);
    }
  };

  const removeConfirmed = async () => {
    if (!confirmDelete) return;
    setDeleting(true);
    try {
      await api.delete(`/memory/${confirmDelete.id}`);
      setConfirmDelete(null);
      await load();
      await refresh();
      notify('Memory deleted');
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setDeleting(false);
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
      {loadError && (
        <div className="banner error" role="alert">
          <Icon name="alert" size={15} />
          <span className="grow">Could not load memories: {loadError}</span>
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

      <div className="stat-strip cols-5" role="group" aria-label="Filter memories by kind">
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
            <button type="button" className="btn small" onClick={() => void exportAll()}>
              <Icon name="download" size={14} /> Export
            </button>
            <button type="button" className="btn primary small" onClick={() => setAdding(true)}>
              <Icon name="plus" size={14} /> Add
            </button>
          </div>
        }
      >
        <div className="row" style={{ marginBottom: 14, gap: 10, flexWrap: 'wrap' }}>
          <SearchInput
            value={query}
            onChange={setQuery}
            placeholder="Search memories…"
            ariaLabel="Search memories"
            className="full"
          />
          <select
            className="select"
            style={{ width: 160 }}
            aria-label="Filter by memory kind"
            value={kind}
            onChange={(event) => setKind(event.target.value)}
          >
            <option value="all">All kinds</option>
            {KINDS.map((name) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </select>
        </div>

        {loading ? (
          <SkeletonRows count={4} />
        ) : visible.length === 0 ? (
          <Empty
            title="No memories match"
            icon="memory"
            action={
              (query || kind !== 'all') && (
                <button
                  type="button"
                  className="btn small"
                  onClick={() => {
                    setQuery('');
                    setKind('all');
                  }}
                >
                  Clear filters
                </button>
              )
            }
          >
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
              const snippet = memory.content.slice(0, 32);
              return (
                <div className="list-row" key={memory.id}>
                  <div className="grow">
                    <div style={{ fontSize: 13, lineHeight: 1.55, color: 'var(--text-strong)' }}>
                      {memory.content}
                    </div>
                    <div
                      className="list-meta"
                      style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap', marginTop: 4 }}
                    >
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
                      type="button"
                      className="icon-btn"
                      aria-label={`Edit memory: ${snippet}`}
                      title="Edit memory"
                      onClick={() => setEditing({ ...memory, tagsText: memory.tags.join(', ') })}
                    >
                      <Icon name="edit" size={13} />
                    </button>
                    <button
                      type="button"
                      className="icon-btn"
                      aria-label={`Delete memory: ${snippet}`}
                      title="Delete memory"
                      onClick={() => setConfirmDelete(memory)}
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
          <form
            className="stack"
            onSubmit={(event) => {
              event.preventDefault();
              void save();
            }}
          >
            <Field
              label="Content"
              error={
                currentContent.length > 0 && contentInvalid
                  ? 'Memory content cannot be whitespace only.'
                  : null
              }
            >
              <textarea
                className="textarea"
                data-autofocus
                placeholder="e.g. Prefers concise TypeScript examples with strict typing"
                aria-invalid={currentContent.length > 0 && contentInvalid}
                value={editing ? editing.content : draft.content}
                onChange={(event) =>
                  editing
                    ? setEditing({ ...editing, content: event.target.value })
                    : setDraft({ ...draft, content: event.target.value })
                }
              />
            </Field>
            <div className="grid cols-2">
              <Field label="Kind">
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
              </Field>
              <Field label={`Importance (${(editing ? editing.importance : draft.importance).toFixed(2)})`}>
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
              </Field>
            </div>
            <Field label="Tags (optional)" hint="Comma-separated labels for organization and search.">
              <input
                className="input"
                placeholder="work, coding, preference"
                value={editing ? editing.tagsText : draft.tagsText}
                onChange={(event) =>
                  editing
                    ? setEditing({ ...editing, tagsText: event.target.value })
                    : setDraft({ ...draft, tagsText: event.target.value })
                }
              />
            </Field>
            <div className="row end">
              <button
                type="button"
                className="btn"
                onClick={() => {
                  setAdding(false);
                  setEditing(null);
                }}
              >
                Cancel
              </button>
              <button type="submit" className="btn primary" disabled={saving || contentInvalid}>
                {saving ? 'Saving…' : 'Save'}
              </button>
            </div>
          </form>
        </Modal>
      )}

      {confirmDelete && (
        <ConfirmModal
          title="Delete memory?"
          message={`Permanently delete “${confirmDelete.content.slice(0, 80)}${confirmDelete.content.length > 80 ? '…' : ''}”?`}
          confirmLabel="Delete"
          danger
          busy={deleting}
          onConfirm={removeConfirmed}
          onClose={() => setConfirmDelete(null)}
        />
      )}
    </div>
  );
}
