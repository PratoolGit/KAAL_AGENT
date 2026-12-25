import { useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../icons';

export interface CommandItem {
  id: string;
  label: string;
  group: string;
  hint?: string;
  icon: string;
  run: () => void;
}

export function CommandPalette({
  open,
  items,
  onClose,
}: {
  open: boolean;
  items: CommandItem[];
  onClose: () => void;
}) {
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items;
    return items.filter(
      (item) =>
        item.label.toLowerCase().includes(q) ||
        item.group.toLowerCase().includes(q) ||
        (item.hint?.toLowerCase().includes(q) ?? false),
    );
  }, [items, query]);

  useEffect(() => {
    if (!open) return;
    setQuery('');
    setSelected(0);
    window.setTimeout(() => inputRef.current?.focus(), 0);
  }, [open]);

  useEffect(() => {
    if (selected >= filtered.length) setSelected(0);
  }, [filtered.length, selected]);

  useEffect(() => {
    if (!open) return;
    const node = listRef.current?.querySelectorAll<HTMLElement>('[role="option"]')[selected];
    node?.scrollIntoView({ block: 'nearest' });
  }, [open, selected]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
      } else if (event.key === 'ArrowDown') {
        event.preventDefault();
        setSelected((cur) => (filtered.length ? (cur + 1) % filtered.length : 0));
      } else if (event.key === 'ArrowUp') {
        event.preventDefault();
        setSelected((cur) =>
          filtered.length ? (cur - 1 + filtered.length) % filtered.length : 0,
        );
      } else if (event.key === 'Enter') {
        const target = filtered[selected];
        if (target) {
          event.preventDefault();
          onClose();
          target.run();
        }
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [open, filtered, selected, onClose]);

  if (!open) return null;

  return (
    <div className="overlay" onClick={onClose} role="presentation">
      <div
        className="cmdk"
        onClick={(event) => event.stopPropagation()}
        role="dialog"
        aria-modal="true"
        aria-label="Command palette"
      >
        <div className="cmdk-input-row">
          <Icon name="search" size={16} />
          <input
            ref={inputRef}
            className="cmdk-input"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Search views, actions, themes…"
            aria-label="Command search"
          />
          <kbd className="kbd">Esc</kbd>
        </div>
        <div className="cmdk-list" role="listbox" ref={listRef}>
          {filtered.length === 0 ? (
            <div className="empty" style={{ padding: '28px 16px' }}>
              <span className="muted small">No matching commands for “{query}”.</span>
            </div>
          ) : (
            filtered.map((item, idx) => (
              <button
                key={item.id}
                type="button"
                role="option"
                aria-selected={idx === selected}
                className={`cmdk-item ${idx === selected ? 'selected' : ''}`}
                onMouseEnter={() => setSelected(idx)}
                onClick={() => {
                  onClose();
                  item.run();
                }}
              >
                <span className="cmdk-icon">
                  <Icon name={item.icon} size={15} />
                </span>
                <span className="grow" style={{ textAlign: 'left' }}>
                  <span className="cmdk-label">{item.label}</span>
                  {item.hint && <span className="cmdk-hint">{item.hint}</span>}
                </span>
                <span className="cmdk-group">{item.group}</span>
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
