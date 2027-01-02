/** The speed check's reading of the Rust app's stage lines (`native/gen/latency.mjs`). */
import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  coldStart,
  measures,
  overLimits,
  requests,
  searches,
  tables,
} from '../../../../native/gen/latency.mjs';

describe('the latency check', () => {
  it('times a spoken search from the last word to the page that the browser shows', () => {
    const log =
      'latency: start hotkey\nlatency: listening 100\nlatency: heard 1750\nlatency: ended-Search-behind0 1800\nlatency: acted 1900\nlatency: start hotkey\nlatency: listening 50\n';
    expect(searches(requests(log), 1500, [2050, Number.NaN])).toEqual([
      "search 1: last word to action 300 ms (silence waited 150, recognition -, action -, ended-Search-behind0), to Google's page 450 ms (budget 500)",
      "search 2: last word to action - ms (silence waited -, recognition -, action -), to Google's page - ms (budget 500)",
    ]);
  });

  it('fails a cold start over its budget, or one that never came', () => {
    expect(overLimits('latency: ready 576\n', 1000)).toEqual([]);
    expect(overLimits('latency: ready 1200\n', 1000)).toEqual([
      'over the limit: ready 1200 > 1000',
    ]);
    expect(overLimits('latency: setup 400\n', 1000)).toEqual(['over the limit: ready - > 1000']);
  });

  it('ends the CI step with a failure for that, with nothing set', () => {
    const log = join(mkdtempSync(join(tmpdir(), 'latency-')), 'latency.log');
    const report = (ready: number): number | null => {
      writeFileSync(log, `latency: ready ${ready}\n`);
      const env = { ...process.env, BEEKEEPER_LATENCY_LIMITS: '' };
      return spawnSync(process.execPath, ['native/gen/latency.mjs', 'report', log, '1000'], { env })
        .status;
    };
    expect(report(576)).toBe(0);
    expect(report(1200)).toBe(1);
    rmSync(dirname(log), { recursive: true });
  });

  it('reads the cold start, and says what it did not reach', () => {
    const log = 'latency: setup 489\nlatency: ready 924\nlatency: start hotkey\nlatency: shown 3\n';
    expect(coldStart(log)).toBe('cold start ms: setup 489, ready 924 (budget 1000)');
    expect(coldStart('latency: setup 489\n')).toContain('ready - ');
  });

  it('reads each request from its start line, stages of 0 ms too, and times below zero', () => {
    const log = [
      'latency: start hotkey',
      'latency: shown 0',
      'latency: listening 210',
      'latency: heard 1400',
      'latency: acted 1500',
      'latency: start wake',
      'latency: shown 12',
    ].join('\n');
    const found = requests(log);
    expect(found).toEqual([
      { source: 'hotkey', shown: 0, listening: 210, heard: 1400, acted: 1500 },
      { source: 'wake', shown: 12 },
    ]);
    // Speech that ends 1400 ms into the recording: the end was taken and acted on before the last word.
    expect(measures(found[0]!, 1400)).toMatchObject({ endOfSpeech: -210, speechToAction: -110 });
    expect(measures(found[1]!, 1400).speechToAction).toBeNull();
  });

  it('reports screenshots and Circle to Search apart, leaving the columns of the bar alone', () => {
    const log = [
      'latency: start capture',
      'latency: screen-read 40',
      'latency: studio-shown 120',
      'latency: start hotkey',
      'latency: shown 20',
      'latency: start circle',
      'latency: circle-shown 90',
      'latency: start ocr',
      'latency: text-read 180',
    ].join('\n');
    const lines = tables(requests(log), 1000);
    expect(lines).toContain('| bar shown | 20 | - | - | 100 |');
    expect(lines).toContain('| screenshot | 40 | 120 | 150 |');
    expect(lines).toContain('| Circle to Search | - | 90 | 150 |');
    expect(lines).toContain('| Circle text read | - | 180 | - |');
  });
});
