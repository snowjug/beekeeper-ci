/** IPC schemas of the smart model's setup, which the Rust app (native/) has. */
import { z } from 'zod';
import type { AutonomyLevel } from '../../guardian/policy';

const out = <T>() => z.custom<T>();
const key = z.string().trim().min(1).max(500);

export const llmChoiceSchema = z.discriminatedUnion('kind', [
  /** The app's own small model on this PC. */
  z.object({ kind: z.literal('local') }),
  z.object({ kind: z.enum(['openai', 'gemini', 'anthropic']), key }),
  z.object({
    kind: z.literal('azure'),
    endpoint: z.string().trim().max(300),
    deployment: z.string().trim().max(64),
    key,
  }),
  z.object({ kind: z.literal('ollama'), model: z.string().trim().min(1).max(100) }),
  /** No smart answers. */
  z.object({ kind: z.literal('off') }),
]);

export type LlmChoice = z.infer<typeof llmChoiceSchema>;

/**
 * Whether the model may do what is asked (`ai.agentEnabled`), and when it asks first (Guardian's autonomy). Only what is
 * named is written: a switch never writes back what another one showed, which may be out of date by then.
 */
export const llmActSchema = z.object({
  on: z.boolean().optional(),
  confirm: z.enum(['ask', 'ask-risky']).optional(),
  /** "Keep questions on this PC" (`ai.localOnly`), switched from the setup. */
  localOnly: z.boolean().optional(),
  /** Takes away the Electron app's monthly limit (`ai.monthlyLimitUsd`), which the Rust app cannot count. */
  removeLimit: z.literal(true).optional(),
});

export type LlmAct = z.infer<typeof llmActSchema>;

export interface LlmStatus {
  /** The choice in use: `local`, `openai`, `ollama`, `off`, the id of a provider of the settings; null when none is. */
  chosen: string | null;
  /** The model may do what is asked. */
  acts: boolean;
  /** Guardian's autonomy: when a step is asked about first. */
  confirm: AutonomyLevel;
  /** "Keep questions on this PC": a model in the cloud is not asked. */
  localOnly: boolean;
  /** The monthly limit on models in the cloud, in dollars, under which none is asked here; null without one. */
  limit?: number | null;
  local: {
    state: 'unsupported' | 'missing' | 'downloading' | 'starting' | 'ready' | 'error';
    receivedBytes: number;
    totalBytes: number;
    message?: string;
  };
  /** The models of an Ollama that runs on this PC. */
  ollama: string[];
  /** The one of them that the settings name. */
  ollamaModel?: string | null;
}

export const llmInvokeSchemas = {
  'llm:status': { input: z.void(), output: out<LlmStatus>() },
  'llm:use': { input: llmChoiceSchema, output: out<LlmStatus>() },
  'llm:act': { input: llmActSchema, output: out<LlmStatus>() },
  'llm:cancel': { input: z.void(), output: out<LlmStatus>() },
};

export const llmEventSchemas = {
  'llm:state': out<LlmStatus>(),
};
