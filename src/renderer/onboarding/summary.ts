import { inNativeApp } from '@renderer/lib/nativeApp';
import type { LlmStatus } from '@shared/ipc/areas/llm.contract';
import type { VoiceModelState } from '@shared/ipc/types';
import type { VoiceLanguage } from '@shared/settings';
import { shownWakePhrase } from '@shared/wake/phrase';
import { percentOf } from './modelFormat';
import type { PackProgress } from './packFormat';
import type { MicTestState } from './types';

export type MicOutcome = 'heard' | 'silent' | 'problem' | 'skipped';
export type SummaryTone = 'good' | 'neutral' | 'warn';
/** Best = natural voice + Whisper; Light = the small offline model and the Windows voices. */
export type Quality = 'best' | 'light';

/** Once the user was heard the microphone is known to work, whatever a later retry does. */
export function micOutcomeOf(heard: boolean, state: MicTestState): MicOutcome {
  if (heard) return 'heard';
  if (state.status === 'error') return 'problem';
  return state.status === 'silent' ? 'silent' : 'skipped';
}

export interface SummaryItem {
  id: 'microphone' | 'language' | 'voice' | 'smart' | 'wakeWord';
  label: string;
  value: string;
  tone: SummaryTone;
}

export interface SetupSnapshot {
  mic: MicOutcome;
  language: VoiceLanguage;
  quality: Quality;
  /** Combined state of the natural voice + Whisper downloads; null while it has not been read. */
  best: PackProgress | null;
  /** The small offline model; null while its status has not been read (yet). */
  model: VoiceModelState | null;
  wakeWord: boolean;
  /** The phrase that the user chose, as the settings keep it; empty or missing is the built-in one. */
  wakePhrase?: string;
  /** What answers beyond the built-in commands (the Rust app only). */
  smart?: LlmStatus | null;
}

const SMART_NAMES: Record<string, string> = {
  openai: 'Your OpenAI key',
  gemini: 'Your Gemini key',
  anthropic: 'Your Claude key',
  azure: 'Your Azure model',
  ollama: 'Ollama',
  off: 'Off — built-in commands only',
};

function smartItem({ chosen, local }: LlmStatus): SummaryItem {
  const item = (value: string, tone: SummaryTone): SummaryItem => ({
    id: 'smart',
    label: 'Smart answers',
    value,
    tone,
  });
  if (!chosen) return item('Not set up', 'neutral');
  if (chosen !== 'local')
    return item(SMART_NAMES[chosen] ?? chosen, chosen === 'off' ? 'neutral' : 'good');
  switch (local.state) {
    case 'ready':
      return item('On this PC', 'good');
    case 'starting':
      return item('On this PC — starting', 'good');
    case 'downloading':
      return item(
        `On this PC — downloading ${percentOf(local.receivedBytes, local.totalBytes)}%, it keeps going`,
        'neutral',
      );
    default:
      return item('On this PC — the download didn’t finish', 'warn');
  }
}

function microphoneItem(mic: MicOutcome): SummaryItem {
  const label = 'Microphone';
  switch (mic) {
    case 'heard':
      return { id: 'microphone', label, value: 'Heard you loud and clear', tone: 'good' };
    case 'silent':
      return {
        id: 'microphone',
        label,
        value: inNativeApp()
          ? 'Didn’t hear anything — check your microphone'
          : 'Didn’t hear anything — check it in Settings > Voice',
        tone: 'warn',
      };
    case 'problem':
      return {
        id: 'microphone',
        label,
        value: inNativeApp()
          ? 'Couldn’t open it — check your system settings'
          : 'Couldn’t open it — check Windows settings',
        tone: 'warn',
      };
    case 'skipped':
      return {
        id: 'microphone',
        label,
        value: 'Skipped',
        tone: 'neutral',
      };
  }
}

const LANGUAGE_NAMES: Record<VoiceLanguage, string> = {
  en: 'English',
  hi: 'Hindi',
  auto: 'Hindi and English',
};

function languageItem(language: VoiceLanguage): SummaryItem {
  return { id: 'language', label: 'Language', value: LANGUAGE_NAMES[language], tone: 'good' };
}

function bestItem(best: PackProgress | null): SummaryItem {
  const label = 'Voice';
  if (!best) return { id: 'voice', label, value: 'Status unavailable', tone: 'neutral' };
  switch (best.phase) {
    case 'ready':
      return {
        id: 'voice',
        label,
        value: 'Ready — natural voice and accurate recognition',
        tone: 'good',
      };
    case 'downloading':
    case 'verifying':
      return {
        id: 'voice',
        label,
        value: `Downloading… ${best.percent}% — it keeps going in the background`,
        tone: 'neutral',
      };
    case 'partial':
      return {
        id: 'voice',
        label,
        value: `Paused at ${best.percent}% — resume it in Settings > Voice`,
        tone: 'neutral',
      };
    case 'error':
      return {
        id: 'voice',
        label,
        value: 'Download failed — try again in Settings > Voice',
        tone: 'warn',
      };
    case 'missing':
      return {
        id: 'voice',
        label,
        value: 'Skipped',
        tone: 'neutral',
      };
  }
}

function lightItem(model: VoiceModelState | null): SummaryItem {
  const label = 'Voice';
  if (!model) return { id: 'voice', label, value: 'Status unavailable', tone: 'neutral' };
  const percent = percentOf(model.receivedBytes, model.totalBytes);
  switch (model.state) {
    case 'ready':
      return { id: 'voice', label, value: 'Ready — voice works offline', tone: 'good' };
    case 'downloading':
      return { id: 'voice', label, value: `Downloading… ${percent}%`, tone: 'neutral' };
    case 'partial':
      return {
        id: 'voice',
        label,
        value: `Paused at ${percent}% — resume it from the assistant`,
        tone: 'neutral',
      };
    case 'error':
      return {
        id: 'voice',
        label,
        value: 'Download failed — try again from the assistant',
        tone: 'warn',
      };
    case 'missing':
      return {
        id: 'voice',
        label,
        value: 'Skipped',
        tone: 'neutral',
      };
  }
}

function wakeWordItem(
  wakeWord: boolean,
  model: VoiceModelState | null,
  phrase: string,
): SummaryItem {
  const label = 'Wake word';
  if (!wakeWord) {
    return {
      id: 'wakeWord',
      label,
      value: 'Off',
      tone: 'neutral',
    };
  }
  if (model?.state === 'ready') {
    return {
      id: 'wakeWord',
      label,
      value: `On — say “${shownWakePhrase(phrase)}”`,
      tone: 'good',
    };
  }
  if (model?.state === 'missing' || model?.state === 'partial' || model?.state === 'error') {
    return {
      id: 'wakeWord',
      label,
      value: 'On — needs the small offline model: download it in Settings > Voice',
      tone: 'neutral',
    };
  }
  return {
    id: 'wakeWord',
    label,
    value: 'On — starts once the voice model is ready',
    tone: 'neutral',
  };
}

/** The recap shown on the last screen (microphone, language, voice, smart answers, wake word). */
export function summarizeSetup({
  mic,
  language,
  quality,
  best,
  model,
  wakeWord,
  wakePhrase = '',
  smart,
}: SetupSnapshot): SummaryItem[] {
  return [
    microphoneItem(mic),
    languageItem(language),
    quality === 'best' ? bestItem(best) : lightItem(model),
    ...(smart ? [smartItem(smart)] : []),
    wakeWordItem(wakeWord, model, wakePhrase),
  ];
}
