/** IPC channel allow-lists of the Rust app's notch: its glass, and the AI agents of Settings > Notch (zod-free: preload
 * scripts import this file). */
import type { WindowRole } from '../../windows';

type Roles = readonly WindowRole[];

export const NOTCH_INVOKE = {
  /** What the glass shows of the bar. */
  'notch:voice': ['assistant'],
  /** The screens that the notch can stay on, by id and model name. None off Windows. */
  'notch:screens': ['settings'],
  /** What Beekeeper and the programs it runs use now, for the notch's settings. */
  'notch:usage': ['settings'],
  /** Which of the notch's shortcuts are taken, and what this PC has (a battery, temperatures). */
  'notch:status': ['settings'],
  /**
   * The AI agents that the notch of the Rust app can follow, and whether each is on this PC and connected. Nothing of them is read while AI agents are off.
   * The Electron app has no notch, and answers none.
   */
  'notch:agents': ['settings'],
  /**
   * Connects one of them (a hook in its settings, asked first in a window of the system and put on record) or takes the hook out.
   * The Electron app answers that it did not.
   */
  'notch:switchAgent': ['settings'],
} as const satisfies Record<string, Roles>;

export const NOTCH_EVENTS = {
  /** A click on the glass. */
  'notch:action': ['assistant'],
} as const satisfies Record<string, Roles>;
