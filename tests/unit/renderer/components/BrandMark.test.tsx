import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { render } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { BrandMark } from '@renderer/components/BrandMark';

const sourceAt = (size: number): string => {
  const { container } = render(<BrandMark size={size} />);
  return decodeURIComponent(container.querySelector('img')?.getAttribute('src') ?? '');
};

const widthOf = (url: string): number =>
  readFileSync(join(process.cwd(), url.replace(/^\//, ''))).readUInt32BE(16);

// The small mark is inlined as a data URL; its title tells it apart.
const SMALL_MARK = 'Beekeeper (16-32 px)';

describe('the logo', () => {
  it.each([18, 32])('is the small mark at %s px, a vector that is sharp at any scale', (size) => {
    expect(sourceAt(size)).toContain(SMALL_MARK);
  });

  it('is the full mark where it is shown large, with pixels enough for a 350 % display', () => {
    const source = sourceAt(72);
    expect(source).not.toContain(SMALL_MARK);
    expect(widthOf(source)).toBeGreaterThanOrEqual(72 * 3.5);
  });
});
