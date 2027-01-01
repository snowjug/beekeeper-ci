/**
 * The settings of the notch of the Rust app on Windows (`native/crates/beekeeper-notch`), whose features follow LiquidNotch
 * (MIT, Copyright (c) 2026 Heska99). The Electron app keeps them as they are and reads none.
 */
import { z } from 'zod';

const Scale = z.number().int().min(70).max(160).default(100);
const Degrees = z.number().int().min(0).max(110);

export const NotchSchema = z.object({
  /** The notch instead of the bar. */
  enabled: z.boolean().default(true),
  shape: z.enum(['pill', 'bezel']).default('pill'),
  glass: z.enum(['smoked', 'crystal']).default('smoked'),
  /** The glass shows what is behind it, live. */
  liveGlass: z.boolean().default(true),
  animations: z.boolean().default(true),
  pillScale: Scale,
  panelScale: Scale,
  /** Where it stays: '' is the main screen, 'pointer' follows the mouse, anything else is a monitor's name. */
  monitor: z.string().max(128).default(''),
  /** Shown in screenshots and screen sharing. */
  capturable: z.boolean().default(false),
  /** The clock shows 12 hours, not 24. */
  hour12: z.boolean().default(false),
  openOnClick: z.boolean().default(false),
  /** "Keep open", switched on the notch itself. */
  pinned: z.boolean().default(false),
  hideInFullscreen: z.boolean().default(true),
  /** Over a video, pushing the pointer to the top centre brings it back; never over a game. */
  callFromEdge: z.boolean().default(true),
  /** Windows notifications drop from it. */
  notifications: z.boolean().default(true),
  /** The last things copied, in memory only. */
  clipboard: z.boolean().default(true),
  /** Files dragged onto it wait on its shelf. */
  shelf: z.boolean().default(true),
  /** A bubble while files come down. */
  downloads: z.boolean().default(true),
  /** Live alerts, and which of them. */
  alerts: z.boolean().default(true),
  alertTracks: z.boolean().default(true),
  alertDevices: z.boolean().default(true),
  alertDownloads: z.boolean().default(true),
  alertPrivacy: z.boolean().default(true),
  alertScreenshots: z.boolean().default(true),
  alertBattery: z.boolean().default(true),
  /** When a game ends, how long it was played and how hot the PC got. */
  playtime: z.boolean().default(true),
  /** Degrees Celsius above which it warns; 0 is off. */
  gpuAlarm: Degrees.default(85),
  cpuAlarm: Degrees.default(90),
  /** AI agents in terminals get a bubble; connecting one writes a hook into its settings, asked first. */
  agents: z.boolean().default(false),
});

export type NotchSettings = z.infer<typeof NotchSchema>;
