/** IPC schemas of the smart model's setup, which the Rust app (native/) has. */
import { z } from 'zod';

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

export interface LlmStatus {
  /** The choice in use: `local`, `openai`, `ollama`, `off`, the id of a provider of the settings; null when none is. */
  chosen: string | null;
  /** "Keep questions on this PC": a model in the cloud is not asked. */
  localOnly: boolean;
  local: {
    state: 'unsupported' | 'missing' | 'downloading' | 'starting' | 'ready' | 'error';
    receivedBytes: number;
    totalBytes: number;
    message?: string;
  };
  /** The models of an Ollama that runs on this PC. */
  ollama: string[];
}

export const llmInvokeSchemas = {
  'llm:status': { input: z.void(), output: out<LlmStatus>() },
  'llm:use': { input: llmChoiceSchema, output: out<LlmStatus>() },
  'llm:cancel': { input: z.void(), output: out<LlmStatus>() },
};

export const llmEventSchemas = {
  'llm:state': out<LlmStatus>(),
};
