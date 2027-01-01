/** IPC channel allow-lists of the Rust app's notch (zod-free). */
import type { WindowRole } from '../../windows';

type Roles = readonly WindowRole[];

export const NOTCH_INVOKE = {
  /** What the glass shows of the bar. */
  'notch:voice': ['assistant'],
} as const satisfies Record<string, Roles>;

export const NOTCH_EVENTS = {
  /** A click on the glass. */
  'notch:action': ['assistant'],
} as const satisfies Record<string, Roles>;
