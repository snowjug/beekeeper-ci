export const APP_NAME = 'Beekeeper';
export const APP_ID = 'com.atharv.beekeeper';

/** The Vosk WebAssembly worker, extracted at build time and served with its own CSP (see csp.ts). */
export const VOSK_WORKER_FILE = 'vosk/vosk-worker.js';

/** The palette of the brand, as `styles/tokens.css` has it. Sky is the working colour; honey means "I hear you / it is on" and little else. */
export const BRAND_COLORS = {
  night: '#0B1426',
  deepSky: '#2A74D9',
  sky: '#5BB8FF',
  honey: '#FFC94D',
  paleHoney: '#FFE7A8',
  frost: '#EAF2FF',
} as const;

export const DEFAULT_HOTKEYS = {
  assistant: 'Ctrl+Shift+Space',
  circle: 'Alt+Shift+C',
  capture: 'Alt+Shift+S',
  dictation: 'Alt+Shift+D',
} as const;
