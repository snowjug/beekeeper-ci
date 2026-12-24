/** IPC channel allow-lists of the smart model's setup, which the Rust app (native/) has (zod-free). */
import type { WindowRole } from '../../windows';

type Roles = readonly WindowRole[];

export const LLM_INVOKE = {
  /** What is chosen, how the app's own model is, and the models that Ollama has. */
  'llm:status': ['settings', 'onboarding'],
  /** Sets up one choice: a key of the user's own is checked and kept first. */
  'llm:use': ['settings', 'onboarding'],
  /** Lets the model do what is asked, or not. */
  'llm:act': ['settings', 'onboarding'],
  /** Stops the download of the app's own model. */
  'llm:cancel': ['settings', 'onboarding'],
} as const satisfies Record<string, Roles>;

export const LLM_EVENTS = {
  'llm:state': ['settings', 'onboarding'],
} as const satisfies Record<string, Roles>;
