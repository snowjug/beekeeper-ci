/** The speed check's reading of the Rust app's stage lines (`native/gen/latency.mjs`). */
import { describe, expect, it } from 'vitest';
import { measures, requests } from '../../../../native/gen/latency.mjs';

describe('the latency check', () => {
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
});
