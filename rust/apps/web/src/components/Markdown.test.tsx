import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { Markdown } from './Markdown';

describe('Markdown', () => {
  it('renders headings, bold text, inline code, and lists', () => {
    render(
      <Markdown
        content={'## Summary\nUse **SQLite** with `WAL` mode.\n- Fast\n- Local'}
      />,
    );
    expect(screen.getByText('Summary')).toBeInTheDocument();
    expect(screen.getByText('SQLite').tagName).toBe('STRONG');
    expect(screen.getByText('WAL').tagName).toBe('CODE');
    expect(screen.getByText('Fast')).toBeInTheDocument();
    expect(screen.getByText('Local')).toBeInTheDocument();
  });

  it('renders fenced code blocks with language and copy button', () => {
    render(<Markdown content={'```rust\nfn main() {}\n```'} />);
    expect(screen.getByText('rust')).toBeInTheDocument();
    expect(screen.getByText('fn main() {}')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Copy code' })).toBeInTheDocument();
  });

  it('blocks unsafe javascript: links', () => {
    render(<Markdown content={'Click [here](javascript:alert(1)) safely.'} />);
    expect(screen.queryByRole('link', { name: 'here' })).not.toBeInTheDocument();
    expect(screen.getByText(/here/)).toBeInTheDocument();
  });

  it('renders markdown tables', () => {
    render(
      <Markdown content={'| Provider | Price |\n| --- | --- |\n| Hetzner | €4 |'} />,
    );
    expect(screen.getByText('Provider')).toBeInTheDocument();
    expect(screen.getByText('Hetzner')).toBeInTheDocument();
    expect(screen.getByText('€4')).toBeInTheDocument();
  });
});
