import { render } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { KaalOrb } from './KaalOrb';

describe('KaalOrb', () => {
  it('applies the requested phase class and dimensions', () => {
    const { container } = render(<KaalOrb size={96} phase="thinking" />);
    const orb = container.firstElementChild as HTMLElement;
    expect(orb.className).toContain('kaal-orb-thinking');
    expect(orb.style.width).toBe('96px');
    expect(orb.style.height).toBe('96px');
  });

  it('scales up smoothly with microphone level when listening', () => {
    const { container } = render(<KaalOrb size={120} phase="listening" level={0.5} />);
    const orb = container.firstElementChild as HTMLElement;
    expect(orb.className).toContain('kaal-orb-listening');
    expect(orb.style.transform).toContain('scale(1.120)');
  });
});
