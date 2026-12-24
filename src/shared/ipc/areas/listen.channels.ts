/** IPC channel allow-lists of listening that the app does itself, as the Rust app (native/) does (zod-free). */
import type { WindowRole } from '../../windows';

type Roles = readonly WindowRole[];

export const LISTEN_INVOKE = {
  /** Starts listening with the app's own microphone and recogniser; null where the page listens itself. */
  'voice:listen': ['assistant'],
  /** More of what the page's microphone hears, for a listening that it is the microphone of. */
  'voice:feed': ['assistant'],
  /** Ends a listening: with `submit` its words are still read, without it nothing more is wanted. */
  'voice:endListen': ['assistant'],
} as const satisfies Record<string, Roles>;

export const LISTEN_EVENTS = {
  'voice:heard': ['assistant'],
} as const satisfies Record<string, Roles>;
