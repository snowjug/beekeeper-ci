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

/** The agents that can be connected to the notch: the keys of `notch::agents::Tool` in native/crates/beekeeper-core. */
export const NOTCH_AGENT_TOOLS = [
  'claude',
  'codex',
  'gemini',
  'copilot',
  'opencode',
  'kilo',
  'qwen',
] as const;

export type NotchAgentTool = (typeof NOTCH_AGENT_TOOLS)[number];

export interface NotchAgent {
  tool: NotchAgentTool;
  name: string;
  /** `missing`: not on this PC. `unreadable`: its settings file cannot be read, so it is left alone. */
  status: 'missing' | 'off' | 'on' | 'unreadable';
  /** Connected, and its hook waits for an answer from the notch. */
  answers: boolean;
  /** The notch can answer its questions. */
  canAnswer: boolean;
}

export interface NotchAgents {
  /** None while AI agents are off. */
  agents: NotchAgent[];
}

export type NotchAgentSwitched = NotchAgents & ({ ok: true } | { ok: false; message: string });

/** A screen of this PC, the main one first. `notch.monitor` holds its id (or its name). */
export interface NotchScreen {
  id: string;
  name: string;
}

export interface NotchScreens {
  screens: NotchScreen[];
}

/** What Beekeeper and the programs it runs use now: percent of the processors (none at the first look) and MB. */
export interface NotchUsage {
  cpu: number | null;
  mb: number;
}

export interface NotchStatus {
  /** By shortcut setting (`keyPanel`…): held by another program, or by Beekeeper's own shortcuts. */
  keys: Partial<Record<string, 'taken' | 'beekeeper'>>;
  /** Null where it is not known, as off Windows. */
  battery: boolean | null;
  /** Whether the last sample had the temperatures of a graphics card and of the processor. */
  gpuSensor: boolean | null;
  cpuSensor: boolean | null;
}

export const notchInvokeSchemas = {
  'notch:voice': { input: notchVoiceSchema, output: z.void() },
  'notch:screens': { input: z.void(), output: out<NotchScreens>() },
  'notch:usage': { input: z.void(), output: out<NotchUsage>() },
  'notch:status': { input: z.void(), output: out<NotchStatus>() },
  'notch:agents': { input: z.void(), output: out<NotchAgents>() },
  'notch:switchAgent': {
    input: z
      .object({ tool: z.enum(NOTCH_AGENT_TOOLS), on: z.boolean(), answers: z.boolean() })
      .strict(),
    output: out<NotchAgentSwitched>(),
  },
};

export const notchEventSchemas = {
  'notch:action': out<NotchAction>(),
};
