/**
 * The brand is night, sky and honey (BRIEF 15b): no purple, violet or pink in any colour of the app's windows, its shared
 * code or the notch. Colours are read as they are written: hex, rgb() and the notch's [r, g, b] and rgba(r, g, b, a).
 */
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

const ROOT = process.cwd();
const WEB = ['src/renderer', 'src/shared', 'src/main'];
const RUST = ['native/crates', 'native/app/src'];

function files(folder: string, extensions: RegExp): string[] {
  return readdirSync(join(ROOT, folder), { withFileTypes: true }).flatMap((entry) => {
    const path = `${folder}/${entry.name}`;
    if (entry.isDirectory()) return files(path, extensions);
    return extensions.test(entry.name) ? [path] : [];
  });
}

const HEX = /#(?:[0-9a-f]{8}|[0-9a-f]{6}|[0-9a-f]{3})(?![0-9a-z])/gi;
const RGB = /rgba?\(\s*(\d{1,3})\s*[, ]\s*(\d{1,3})\s*[, ]\s*(\d{1,3})/g;
const TRIPLE = /\[\s*(\d{1,3}),\s*(\d{1,3}),\s*(\d{1,3})\s*\]/g;
const CLASS =
  /\b(?:bg|text|from|via|to|ring|border|fill|stroke|shadow|outline)-(?:violet|purple|fuchsia|pink|indigo)-\d{2,3}\b/g;

/** Whether a colour reads as purple or pink: a saturated hue from blue-violet to rose, neither near black nor near white. */
function purplish([red, green, blue]: number[]): boolean {
  const [r, g, b] = [red ?? 0, green ?? 0, blue ?? 0].map((channel) => channel / 255);
  const max = Math.max(r ?? 0, g ?? 0, b ?? 0);
  const min = Math.min(r ?? 0, g ?? 0, b ?? 0);
  const chroma = max - min;
  const light = (max + min) / 2;
  if (chroma === 0 || light < 0.15 || light > 0.9) return false;
  if (chroma / (1 - Math.abs(2 * light - 1)) < 0.25) return false;
  const sector =
    max === r
      ? ((g ?? 0) - (b ?? 0)) / chroma
      : max === g
        ? ((b ?? 0) - (r ?? 0)) / chroma + 2
        : ((r ?? 0) - (g ?? 0)) / chroma + 4;
  const hue = (sector * 60 + 360) % 360;
  return hue > 250 && hue < 345;
}

function fromHex(hex: string): number[] {
  const digits = hex.slice(1);
  const full = digits.length === 3 ? [...digits].map((d) => d + d).join('') : digits.slice(0, 6);
  return [0, 2, 4].map((at) => Number.parseInt(full.slice(at, at + 2), 16));
}

/** An app's own colour, for its notifications: Slack's. */
const THEIRS = new Set(['native/crates/beekeeper-core/src/notch/notifications.rs: [224, 30, 90]']);
/** The off-screen bench draws made-up covers and wallpapers: not colours of the app. */
const BENCH = /\/banco(_moto)?\.rs$/;

function found(path: string): string[] {
  const text = readFileSync(join(ROOT, path), 'utf8').split(
    /#\[cfg\(test\)\]\s*(?:pub(?:\(crate\))? )?mod /,
  )[0] as string;
  const hits: string[] = [];
  const note = (what: string) => hits.push(`${path}: ${what}`);
  for (const match of text.matchAll(HEX)) if (purplish(fromHex(match[0]))) note(match[0]);
  for (const pattern of [RGB, ...(path.endsWith('.rs') ? [TRIPLE] : [])]) {
    for (const match of text.matchAll(pattern)) {
      if (purplish(match.slice(1, 4).map(Number))) note(match[0]);
    }
  }
  for (const match of text.matchAll(CLASS)) note(match[0]);
  return hits.filter((hit) => !THEIRS.has(hit));
}

describe('the colours of the brand', () => {
  it('knows purple and pink from sky, honey and night', () => {
    for (const colour of ['#7c4dff', '#a855f7', '#ff5ac8', '#e1306c']) {
      expect(purplish(fromHex(colour)), colour).toBe(true);
    }
    for (const colour of [
      '#0b1426',
      '#2a74d9',
      '#5bb8ff',
      '#ffc94d',
      '#ffe7a8',
      '#eaf2ff',
      '#ff6b5e',
    ]) {
      expect(purplish(fromHex(colour)), colour).toBe(false);
    }
  });

  it('has no purple or pink anywhere in the app or the notch', () => {
    const sources = [
      ...WEB.flatMap((folder) => files(folder, /\.(css|tsx?|html|svg)$/)),
      ...RUST.flatMap((folder) => files(folder, /\.rs$/)).filter((path) => !BENCH.test(path)),
    ];
    expect(sources.length).toBeGreaterThan(200);
    expect(sources.flatMap(found)).toEqual([]);
  });
});
