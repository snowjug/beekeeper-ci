// The words that "Ask about this" sends with a circled picture (src/main/ai/prompt.ts, openaiWire.ts), for the Rust port.
import { toWireMessages } from '../../src/main/ai/openaiWire';
import { buildVisionMessages } from '../../src/main/ai/prompt';
import { PERSONALITIES, type Personality } from '../../src/shared/ai/style';

interface Case {
  personality: Personality;
  instructions: string;
  question: string | null;
}

const CASES: readonly Case[] = [
  ...PERSONALITIES.map((personality) => ({ personality, instructions: '', question: null })),
  { personality: 'balanced', instructions: '', question: '' },
  { personality: 'balanced', instructions: '', question: '   ' },
  { personality: 'balanced', instructions: '', question: '  What colour is the car?  ' },
  {
    personality: 'teacher',
    instructions: '  Reply in Hindi.\r\n\r\n\r\n\r\nKeep\tit\u0007 short.\r  ',
    question: 'यह क्या है?',
  },
  { personality: 'brief', instructions: 'x'.repeat(1600), question: 'why?' },
];

export function visionCases() {
  return CASES.map(({ personality, instructions, question }) => ({
    personality,
    instructions,
    question,
    messages: toWireMessages(
      buildVisionMessages(Buffer.from('png'), question ?? undefined, { personality, instructions }),
    ),
  }));
}
