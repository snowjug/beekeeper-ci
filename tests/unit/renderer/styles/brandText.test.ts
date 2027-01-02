import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { contrastRatio } from '@shared/appearance/accent';
import { colourOf, DARK, INDEX, LIGHT } from './tokens';

// c-ui 092516 F2 (P1): the colour of the brand is the colour of text (the result of the calculator, the About title and the headings of the tour), and a bright colour of it could not be read on a light surface.
describe('the colour of the brand as the colour of text', () => {
  it.each([
    ['dark', DARK],
    ['light', LIGHT],
  ])('holds AA on the solid surface of the %s theme', (_name, theme) => {
    const ratio = contrastRatio(
      colourOf(theme, '--bk-brand-text'),
      colourOf(theme, '--bk-surface-solid'),
    );
    expect(ratio).toBeGreaterThanOrEqual(4.5);
  });

  it('is one solid colour, never a gradient', () => {
    const start = INDEX.indexOf('.bk-brand-text {');
    const painted = INDEX.slice(start, INDEX.indexOf('}', start));
    expect(painted).toContain('color: var(--bk-brand-text);');
    expect(painted).not.toMatch(/gradient|transparent/);
  });
});

/** Violet, purple, magenta and pink: a hue from 245 to 345 degrees of a colour that has one. */
function isPurpleOrPink([r, g, b]: readonly number[]): boolean {
  const [x = 0, y = 0, z = 0] = [r, g, b].map((channel) => (channel ?? 0) / 255);
  const high = Math.max(x, y, z);
  const spread = high - Math.min(x, y, z);
  const lightness = high - spread / 2;
  if (spread === 0 || lightness < 0.08 || lightness > 0.95) return false;
  if (spread / (1 - Math.abs(2 * lightness - 1)) <= 0.18) return false;
  const sector =
    high === x
      ? ((y - z) / spread + 6) % 6
      : high === y
        ? (z - x) / spread + 2
        : (x - y) / spread + 4;
  return sector * 60 >= 245 && sector * 60 <= 345;
}

// The owner's word of 2 January: no purple or pink anywhere.
describe('the palette of the interface', () => {
  it('has no purple or pink in a colour that is written out in the sources of the windows', () => {
    const found: string[] = [];
    for (const root of ['src/renderer', 'src/shared']) {
      for (const name of readdirSync(root, { recursive: true }) as string[]) {
        if (!/\.(css|tsx?)$/.test(name)) continue;
        const text = readFileSync(join(root, name), 'utf8');
        for (const [written, hex] of text.matchAll(/#([0-9a-f]{6}|[0-9a-f]{3})(?![0-9a-z_])/gi)) {
          const digits = (hex ?? '').length === 3 ? [...(hex ?? '')].map((d) => d + d) : null;
          const full = digits?.join('') ?? hex ?? '';
          const channels = [0, 2, 4].map((at) => Number.parseInt(full.slice(at, at + 2), 16));
          if (isPurpleOrPink(channels)) found.push(`${name}: ${written}`);
        }
        for (const [written, ...channels] of text.matchAll(
          /rgba?\(\s*(\d+)[ ,]+(\d+)[ ,]+(\d+)/g,
        )) {
          if (isPurpleOrPink(channels.map(Number))) found.push(`${name}: ${written})`);
        }
      }
    }
    expect(found).toEqual([]);
  });
});
