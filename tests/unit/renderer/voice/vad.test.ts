import { describe, expect, it } from 'vitest';
import {
  DEFAULT_ENDPOINT_OPTIONS,
  EndpointDetector,
  type EndpointEvent,
} from '@renderer/lib/voice/vad';

/** `ms` of sound at `rms`, 100 ms at a time: every event but the quiet ones, with when it came. */
function push(detector: EndpointDetector, rms: number, ms: number): [EndpointEvent, number][] {
  const events: [EndpointEvent, number][] = [];
  for (let at = 100; at <= ms; at += 100) {
    const event = detector.push(rms, 100);
    if (event !== 'none') events.push([event, at]);
  }
  return events;
}

describe('the end of speech', () => {
  it('tells a pause, then ends a short request after 0.9 s of silence', () => {
    const detector = new EndpointDetector(DEFAULT_ENDPOINT_OPTIONS);
    push(detector, 0.1, 1000);
    expect(push(detector, 0, 1000)).toEqual([
      ['pause', 400],
      ['speech-end', 900],
    ]);
  });

  it('tells each pause of a sentence once', () => {
    const detector = new EndpointDetector(DEFAULT_ENDPOINT_OPTIONS);
    push(detector, 0.1, 1000);
    expect(push(detector, 0, 600)).toEqual([['pause', 400]]);
    push(detector, 0.1, 500);
    expect(push(detector, 0, 600)).toEqual([['pause', 400]]);
  });

  it('waits longer in a long sentence', () => {
    const detector = new EndpointDetector(DEFAULT_ENDPOINT_OPTIONS);
    push(detector, 0.1, 6000);
    expect(push(detector, 0, 1200).at(-1)).toEqual(['speech-end', 1200]);
  });

  it('keeps the longer wait of push-to-talk', () => {
    const detector = new EndpointDetector({ ...DEFAULT_ENDPOINT_OPTIONS, silenceMs: 2600 });
    push(detector, 0.1, 6000);
    expect(push(detector, 0, 2600).at(-1)).toEqual(['speech-end', 2600]);
  });
});
