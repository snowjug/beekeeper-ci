import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { colourOf, DARK, INDEX, interfaceFiles, LIGHT, ROOT } from './tokens';
import { contrastRatio, SURFACES } from '@shared/appearance/accent';

const SOURCES = join(process.cwd(), 'src/renderer');

/** The hue of a colour in degrees. */
function hueOf(hex: string): number {
  const [r = 0, g = 0, b = 0] = [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16));
  const high = Math.max(r, g, b);
  const spread = high - Math.min(r, g, b);
  const sector =
    high === r
      ? ((g - b) / spread + 6) % 6
      : high === g
        ? (b - r) / spread + 2
        : (r - g) / spread + 4;
  return sector * 60;
}

describe('the colour of a warning, which an accent of the user never changes', () => {
  it('is orange in both themes, well apart from the honey, and is not made of the accent', () => {
    for (const theme of [DARK, LIGHT]) {
      for (const name of ['--bk-warning', '--bk-warning-text']) {
        const hue = hueOf(colourOf(theme, name));
        expect(hue, name).toBeGreaterThanOrEqual(15);
        expect(hue, name).toBeLessThanOrEqual(30);
        expect(theme.get(name)).not.toMatch(/var\(/);
      }
    }
    expect(hueOf(colourOf(ROOT, '--bk-honey'))).toBeGreaterThan(40);
  });

  it('holds the contrast of text on the solid surface of each theme, and is a colour of the classes of the interface', () => {
    expect(
      contrastRatio(colourOf(DARK, '--bk-warning-text'), SURFACES.dark),
    ).toBeGreaterThanOrEqual(4.5);
    expect(
      contrastRatio(colourOf(LIGHT, '--bk-warning-text'), SURFACES.light),
    ).toBeGreaterThanOrEqual(4.5);
    expect(INDEX).toContain('--color-warning: var(--bk-warning);');
    expect(INDEX).toContain('--color-warning-text: var(--bk-warning-text);');
  });

  it('is what every warning, refusal and alert of the interface is painted with: none of them takes the accent', () => {
    const tones = /^\s*(?:warning|warn|refused|denied)\s*:.*\baccent(?:-text|-contrast)?\b/;
    const found: string[] = [];
    for (const { path, text } of interfaceFiles()) {
      text.split('\n').forEach((line, index) => {
        if (tones.test(line)) found.push(`${path}:${String(index + 1)}: ${line.trim()}`);
      });
      for (const alert of text.matchAll(/role="alert"[^>]*>/g)) {
        if (/\baccent-/.test(alert[0])) found.push(`${path}: an alert painted with the accent`);
      }
    }
    expect(found).toEqual([]);
  });

  it('is what the notice that the screen is in use is painted with', () => {
    const text = readFileSync(join(SOURCES, 'assistant/cards/tasks.tsx'), 'utf8');
    const paint =
      /className="([^"]*)"\s*>\s*<Icon name="screenshot"[^>]*\/>\s*Using your screen/.exec(text);
    expect(paint?.[1]).toContain('text-warning-text');
    expect(paint?.[1]).not.toContain('accent');
  });
});
