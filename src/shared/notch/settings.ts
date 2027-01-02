/**
 * The settings of the notch of the Rust app on Windows (`native/crates/beekeeper-notch`), whose features follow LiquidNotch
 * (MIT, Copyright (c) 2026 Heska99). The Electron app keeps them as they are and reads none.
 */
import { z } from 'zod';

const Scale = z.number().int().min(70).max(160).default(100);
const Degrees = z.number().int().min(0).max(110);
/** A global shortcut: off, or its Ctrl or its Win combination (`notch::keys` of the Rust app). */
const Shortcut = z.enum(['off', 'ctrl', 'win']).default('off');

/** What the pill can show beside the clock, by the names the Rust app reads. */
export const NOTCH_PICKS = [
  'gpu',
  'cpu',
  'gpu-load',
  'cpu-load',
  'ram',
  'vram',
  'watts',
  'network',
  'weather',
  'date',
  'battery',
  'ai-usage',
] as const;
export type NotchPick = (typeof NOTCH_PICKS)[number];

export const MAX_NOTCH_PICKS = 4;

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
  /** Stays beside other windows, hides while one is maximized or snapped under it, or shows on the desktop only. */
  otherWindows: z.enum(['visible', 'stepAside', 'desktopOnly']).default('visible'),
  hideInFullscreen: z.boolean().default(true),
  /** Over a video, pushing the pointer to the top centre brings it back; never over a game. */
  callFromEdge: z.boolean().default(true),
  /** Windows notifications drop from it. */
  notifications: z.boolean().default(true),
  /** Off, they only wait in its list. */
  notificationBanners: z.boolean().default(true),
  /** The last things copied, in memory only. */
  clipboard: z.boolean().default(true),
  /** Files dragged onto it wait on its shelf. */
  shelf: z.boolean().default(true),
  /** A bubble while files come down. */
  downloads: z.boolean().default(true),
  /** The panel's pages; the shelf, the clipboard and the agents have switches of their own. */
  pageHome: z.boolean().default(true),
  pageMedia: z.boolean().default(true),
  pageSystem: z.boolean().default(true),
  pageTimer: z.boolean().default(true),
  /** Which bubbles show beside the pill; downloads is above. */
  bubbleTimer: z.boolean().default(true),
  bubbleNotifications: z.boolean().default(true),
  bubbleShelf: z.boolean().default(true),
  bubbleFinished: z.boolean().default(true),
  /** The switches that "Custom" had off, by name, kept while "Essential" or "Everything" is on. */
  customShow: z.string().max(512).default(''),
  /** Fewer frames: always, never, or only on battery. */
  performance: z.enum(['auto', 'smooth', 'saver']).default('auto'),
  /** "Copy text" from the screen: its button and shortcut. */
  copyText: z.boolean().default(true),
  /** Live alerts, and which of them. */
  alerts: z.boolean().default(true),
  alertDuration: z.enum(['short', 'normal', 'long']).default('normal'),
  alertTracks: z.boolean().default(true),
  alertDevices: z.boolean().default(true),
  alertDownloads: z.boolean().default(true),
  alertPrivacy: z.boolean().default(true),
  alertScreenshots: z.boolean().default(true),
  /** Off by default, as LiquidNotch has it. */
  alertBattery: z.boolean().default(false),
  /** The microphone's mute and Caps Lock. */
  alertKeys: z.boolean().default(true),
  /** "Welcome back" when the PC is unlocked. */
  alertGreeting: z.boolean().default(true),
  /** When a game ends, how long it was played and how hot the PC got. */
  playtime: z.boolean().default(true),
  /** Degrees Celsius above which it warns; 0 is off. */
  gpuAlarm: Degrees.default(85),
  cpuAlarm: Degrees.default(90),
  /** AI agents in terminals get a bubble; connecting one writes a hook into its settings, asked first. */
  agents: z.boolean().default(false),
  /** What an agent asks shows on a card; off, each asks in its own window. */
  agentsShowAsks: z.boolean().default(true),
  /** The edge stays lit while an agent waits for you. */
  waitingGlow: z.boolean().default(true),
  agentsT3: z.boolean().default(true),
  agentsAntigravity: z.boolean().default(true),
  keyPanel: Shortcut,
  keyNotifications: Shortcut,
  keyCopyText: Shortcut,
  keyMicrophone: Shortcut,
  keyAgents: Shortcut,
  /** Ctrl+Alt+N calls it over a full screen, registered only while one shows. */
  keyFullScreen: z.boolean().default(true),
  /** What the pill shows beside the clock and Home shows large, in the person's order. */
  picks: z.array(z.enum(NOTCH_PICKS)).max(MAX_NOTCH_PICKS).default(['gpu', 'cpu', 'weather']),
  /** While music plays the pill shows the song; off, it keeps the picks. */
  musicInPill: z.boolean().default(true),
  /** The Controls page's second slider is the screen's brightness instead of the microphone's level. */
  brightnessSlider: z.boolean().default(false),
  /** The playing song's words, looked up on lrclib.net by title and artist; never in a private session. */
  lyrics: z.boolean().default(false),
  /** The panel's Quiet switch, kept across restarts. */
  quiet: z.boolean().default(false),
  /** The panel's Stay awake switch, kept across restarts. */
  stayAwake: z.boolean().default(false),
  /** The AI agent pinned in the pill; '' is whichever is in use. */
  aiAgent: z.string().max(100).default(''),
  /** AI limits say what is left, not what is used. */
  aiLeft: z.boolean().default(true),
  /** Says when an AI limit passes 90% used. */
  alertAiLimits: z.boolean().default(true),
});

export type NotchSettings = z.infer<typeof NotchSchema>;
