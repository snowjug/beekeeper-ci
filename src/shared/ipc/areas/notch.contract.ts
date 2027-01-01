/** IPC schemas of the AI agents of Settings > Notch. */
import { z } from 'zod';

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

const out = <T>() => z.custom<T>();

export const notchInvokeSchemas = {
  'notch:agents': { input: z.void(), output: out<NotchAgents>() },
  'notch:switchAgent': {
    input: z
      .object({ tool: z.enum(NOTCH_AGENT_TOOLS), on: z.boolean(), answers: z.boolean() })
      .strict(),
    output: out<NotchAgentSwitched>(),
  },
};
