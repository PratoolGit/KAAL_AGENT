import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { Badge, ConfirmModal, Empty, Field, Panel, TableWrap, formatTime } from './ui';

describe('formatTime', () => {
  it('formats ISO timestamps', () => {
    expect(formatTime('2026-12-20T06:59:00Z')).toMatch(/Dec 20/);
  });

  it('handles empty values', () => {
    expect(formatTime(null)).toBe('—');
    expect(formatTime(undefined)).toBe('—');
  });
});

describe('Panel', () => {
  it('renders title, subtitle and actions', () => {
    render(
      <Panel title="Memory" subtitle="Stored locally" actions={<button>Add</button>}>
        <p>body</p>
      </Panel>,
    );
    expect(screen.getByText('Memory')).toBeInTheDocument();
    expect(screen.getByText('Stored locally')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Add' })).toBeInTheDocument();
    expect(screen.getByText('body')).toBeInTheDocument();
  });
});

describe('Badge', () => {
  it('applies the requested tone class', () => {
    render(<Badge tone="green">connected</Badge>);
    const badge = screen.getByText('connected');
    expect(badge.className).toContain('green');
  });
});

describe('Empty', () => {
  it('renders guidance text', () => {
    render(
      <Empty title="No memories" icon="memory">
        Add one to begin.
      </Empty>,
    );
    expect(screen.getByText('No memories')).toBeInTheDocument();
    expect(screen.getByText('Add one to begin.')).toBeInTheDocument();
  });
});

describe('Field', () => {
  it('renders inline alert error and hides hint when invalid', () => {
    render(
      <Field label="Budget" hint="Helpful hint" error="Must be >= 0">
        <input aria-label="Budget" />
      </Field>,
    );
    expect(screen.getByRole('alert')).toHaveTextContent('Must be >= 0');
    expect(screen.queryByText('Helpful hint')).not.toBeInTheDocument();
  });
});

describe('ConfirmModal', () => {
  it('invokes confirm and close callbacks', () => {
    const onConfirm = vi.fn();
    const onClose = vi.fn();
    render(
      <ConfirmModal
        title="Delete item?"
        message="This cannot be undone."
        confirmLabel="Delete"
        danger
        onConfirm={onConfirm}
        onClose={onClose}
      />,
    );
    expect(screen.getByRole('dialog', { name: 'Delete item?' })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Delete' }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});

describe('TableWrap', () => {
  it('exposes a keyboard-focusable labeled region', () => {
    render(
      <TableWrap label="MCP tools">
        <table>
          <thead>
            <tr>
              <th scope="col">Tool</th>
            </tr>
          </thead>
        </table>
      </TableWrap>,
    );
    const region = screen.getByRole('region', { name: 'MCP tools' });
    expect(region).toHaveAttribute('tabindex', '0');
  });
});
