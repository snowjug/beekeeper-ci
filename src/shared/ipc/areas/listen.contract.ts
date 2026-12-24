/** IPC schemas of listening that the app does itself, as the Rust app (native/) does. */
import { z } from 'zod';

const out = <T>() => z.custom<T>();
const session = z.number().int().positive();
/** Audio at 16 kHz: at most 5 s of it at once. */
const samples = z.array(z.number()).max(80_000);

/**
 * `command`: a request, which ends at a pause. `answer`: the answer to a question. `held`: push-to-talk, which only
 * `voice:endListen` ends.
 */
export type ListenMode = 'command' | 'answer' | 'held';

/** What a listening says of itself. It ends with one `final`, `nothing` or `failed`. */
export type VoiceHeard = { session: number } & (
  | {
      kind: 'level';
      /** The RMS of the sound of the last moment, 0..1. */
      level: number;
    }
  /** All the words of the utterance so far. */
  | { kind: 'partial'; text: string }
  | { kind: 'final'; text: string; lang: string }
  | { kind: 'nothing' }
  | { kind: 'failed'; message: string }
);

export const listenInvokeSchemas = {
  'voice:listen': {
    input: z.object({
      mode: z.enum(['command', 'answer', 'held']),
      /**
       * The page is the microphone of it, after a voice cut an answer: what it heard of it already, read first, then what
       * `voice:feed` brings. The app then opens none of its own, so that nothing falls between the two.
       */
      audio: samples.optional(),
    }),
    output: out<{ session: number } | null>(),
  },
  'voice:feed': { input: z.object({ session, audio: samples }), output: z.void() },
  'voice:endListen': { input: z.object({ session, submit: z.boolean() }), output: z.void() },
};

export const listenEventSchemas = {
  'voice:heard': out<VoiceHeard>(),
};
