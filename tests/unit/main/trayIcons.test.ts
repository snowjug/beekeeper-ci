import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { Resvg } from '@resvg/resvg-js';
import { describe, expect, it } from 'vitest';

const decoded = new Map<string, Buffer>();

/** The pixels of a committed 16 px tray frame, as Windows shows it at 100 % scaling. */
function pixels(state: string, theme: string): Buffer {
  const file = `tray-${state}-${theme}.png`;
  let image = decoded.get(file);
  if (image === undefined) {
    const png = readFileSync(join(process.cwd(), 'assets', 'tray', file));
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><image width="16" height="16" href="data:image/png;base64,${png.toString('base64')}"/></svg>`;
    image = new Resvg(svg, { font: { loadSystemFonts: false } }).render().pixels;
    decoded.set(file, image);
  }
  return image;
}

/** How many of the 256 pixels look clearly different. */
function differing(a: Buffer, b: Buffer): number {
  let count = 0;
  for (let at = 0; at < a.length; at += 4) {
    if ([0, 1, 2, 3].some((k) => Math.abs((a[at + k] ?? 0) - (b[at + k] ?? 0)) > 48)) count += 1;
  }
  return count;
}

const FRAMES = Array.from({ length: 8 }, (_, frame) => `listening-${String(frame)}`);

describe.each(['light', 'dark'])('the tray icons on a %s taskbar', (theme) => {
  it('tell idle, armed and every listening frame apart at 16 px', () => {
    for (const state of ['idle', 'armed']) {
      for (const other of ['idle', 'armed', ...FRAMES].filter((name) => name !== state)) {
        const count = differing(pixels(state, theme), pixels(other, theme));
        expect(count, `${state} and ${other}`).toBeGreaterThanOrEqual(24);
      }
    }
  });

  it('move in every step of the listening loop', () => {
    FRAMES.forEach((frame, i) => {
      const next = FRAMES[(i + 1) % FRAMES.length] ?? '';
      const count = differing(pixels(frame, theme), pixels(next, theme));
      expect(count, `${frame} to ${next}`).toBeGreaterThanOrEqual(4);
    });
  });
});
