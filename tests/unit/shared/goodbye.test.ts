import { describe, expect, it } from 'vitest';
import { isGoodbye } from '@shared/speech/goodbye';

describe('isGoodbye', () => {
  it.each([
    'Ok done.',
    'Bye!',
    'Okay, bye bye',
    "That's all, thanks",
    'Thank you, bye',
    'stop listening',
    'Chalo bye',
    'Bas ho gaya',
    'ठीक है बस',
    'अलविदा',
  ])('takes %j as the end', (said) => {
    expect(isGoodbye(said)).toBe(true);
  });

  it.each([
    'ho gaya?',
    'is it done',
    'bye the way what time is it',
    'that is all I know about Kerala, tell me more',
    'search for goodbye',
    'ok',
    'done with the dishes, set a timer',
  ])('goes on after %j', (said) => {
    expect(isGoodbye(said)).toBe(false);
  });
});
