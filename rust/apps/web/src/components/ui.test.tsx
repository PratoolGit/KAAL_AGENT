import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { Badge, Empty, Panel, formatTime } from './ui';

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
