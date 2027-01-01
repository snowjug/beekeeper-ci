/** IPC of the Rust app's notch (Windows): the bar's page is its brain, and the glass mirrors what the page shows. */
import { z } from 'zod';

const out = <T>() => z.custom<T>();
const words = z.string().max(4_000);
const line = z.string().max(400);

const tone = z.enum(['neutral', 'success', 'warning', 'error', 'danger', 'primary']);
const button = z.object({ id: z.string().min(1).max(40), label: line, tone });

const answer = z.object({
  id: z.string().max(100),
  icon: z.string().max(40),
  tone,
  title: line,
  detail: line,
  body: z.string().max(20_000),
  rows: z.array(z.object({ icon: z.string().max(40), title: line, detail: line })).max(8),
  buttons: z.array(button).max(8),
  footnote: line,
});

/** What the glass shows of the bar, sent whole at every change (`beekeeper_notch::view::Voice`). */
export const notchVoiceSchema = z.object({
  state: z.enum(['idle', 'open', 'listening', 'thinking', 'speaking']),
  words,
  input: words,
  hint: line,
  answer: answer.nullable(),
  notice: z.object({ text: line, tone, button: button.nullable() }).nullable(),
});

export type NotchVoice = z.infer<typeof notchVoiceSchema>;
export type NotchAnswer = z.infer<typeof answer>;
export type NotchButton = z.infer<typeof button>;

/** A click on the glass, for the page to act on. */
export type NotchAction = { type: 'button'; id: string } | { type: 'cancel' } | { type: 'listen' };

export const notchInvokeSchemas = {
  'notch:voice': { input: notchVoiceSchema, output: z.void() },
};

export const notchEventSchemas = {
  'notch:action': out<NotchAction>(),
};
