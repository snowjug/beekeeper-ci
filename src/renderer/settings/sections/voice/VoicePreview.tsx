/**
 * Voice, as set, live: the wake words light up when heard, the voice plays a sample while its bars move, and the
 * microphone test shows its level.
 */
import { useEffect, useState } from 'react';
import { Button } from '@renderer/components/Button';
import { shownWakePhrase } from '@shared/wake/phrase';
import { inNativeApp } from '@renderer/lib/nativeApp';
import { useSettingsStore, useView } from '../../context';
import { useVoicePreview } from '../../hooks/useVoicePreview';
import { useVoiceSample } from '../../hooks/useVoiceSample';
import { sampleLanguage } from '../../lib/samples';
import { PreviewStage } from '../../ui/PreviewStage';
import { MicTestRow } from './MicTestRow';

/** For how long the chip stays lit after the wake word was heard. */
const LIT_MS = 2500;
const EXTRA_WAKE_WORDS = ['Hey Jarvis', 'Hey Bee', 'Wake up'];

/** Whether the wake word was heard in the last moments, from the stamp of the listener's report. */
function useJustHeard(heardAt: number | undefined): boolean {
  const [lit, setLit] = useState(false);
  useEffect(() => {
    if (heardAt === undefined || Date.now() - heardAt >= LIT_MS) return;
    setLit(true);
    const timer = window.setTimeout(() => setLit(false), LIT_MS - (Date.now() - heardAt));
    return () => window.clearTimeout(timer);
  }, [heardAt]);
  return lit;
}

function WakeChips({
  phrases,
  armed,
  heard,
}: {
  phrases: string[];
  armed: boolean;
  heard: boolean;
}) {
  return (
    <div className="flex flex-wrap justify-center gap-2.5" data-testid="wake-chips">
      {phrases.map((phrase, at) => {
        // The first is the phrase that the settings name; only that one lights, as the listener does not say which.
        const lit = heard && at === 0;
        return (
          <span
            key={phrase}
            data-lit={lit}
            className={`rounded-full px-3 py-1 text-[12.5px] font-semibold transition-[transform,background-color,color] duration-[var(--bk-dur-base)] ${
              lit
                ? 'scale-105 bg-honey text-night'
                : armed
                  ? 'bg-white/15 text-white ring-1 ring-honey/70'
                  : 'bg-white/10 text-white/60'
            }`}
          >
            “{phrase}”
          </span>
        );
      })}
    </div>
  );
}

const BARS = [0, 1, 2, 3, 4, 5, 6];

/** Says a sentence with the voice that is set, where this window can. */
function Sample() {
  const { voice } = useView();
  const natural = useVoiceSample();
  const system = useVoicePreview();
  const ready = useSettingsStore((state) => state.speech?.packs['supertonic-3'].state === 'ready');
  if (voice.ttsEngine !== 'natural' && voice.ttsEngine !== 'system') {
    return <p className="text-[12.5px] text-white/75">Replies are spoken by the cloud voice.</p>;
  }
  const playing = voice.ttsEngine === 'natural' ? natural.phase !== 'idle' : system.speaking;
  const toggle = (): void => {
    if (playing) {
      natural.stop();
      system.stop();
    } else if (voice.ttsEngine === 'natural') {
      natural.play(voice.naturalVoice, sampleLanguage(voice.language), voice.naturalSpeed);
    } else {
      system.play(voice.ttsVoiceUri, voice.ttsRate);
    }
  };
  const missing = voice.ttsEngine === 'natural' && !ready && !playing;
  return (
    <div className="flex flex-col items-center gap-1.5">
      <div className="flex items-center gap-3">
        <span aria-hidden className="flex h-6 items-center gap-[3px]">
          {BARS.map((bar) => (
            <span
              key={bar}
              className={`w-[3px] rounded-full bg-sky ${playing ? 'bk-wave' : ''}`}
              style={{ height: 8 + ((bar * 5) % 13), animationDelay: `${bar * 90}ms` }}
            />
          ))}
        </span>
        <Button size="sm" icon={playing ? 'stop' : 'play'} disabled={missing} onClick={toggle}>
          {playing ? 'Stop' : 'Hear the voice'}
        </Button>
      </div>
      {missing ? (
        <p className="text-[12px] text-white/70">Download the voice pack below to hear it.</p>
      ) : null}
    </div>
  );
}

export function VoicePreview() {
  const { voice } = useView();
  const wake = useSettingsStore((state) => state.wake);
  const heard = useJustHeard(wake?.heardAt);
  const armed = voice.wakeWord && wake?.state === 'armed';
  const more = inNativeApp()
    ? [...(voice.wakeExtras ? EXTRA_WAKE_WORDS : []), ...(voice.wakeBee ? ['Bee'] : [])]
    : [];
  const phrases = [shownWakePhrase(voice.wakePhrase), ...more];
  return (
    <PreviewStage
      label="Your voice settings, live"
      caption={voice.wakeWord ? 'Say the wake word: it lights up.' : 'The wake word is off.'}
      below={
        <div className="mt-2 rounded-[14px] bg-raised">
          <MicTestRow
            deviceId={inNativeApp() ? 'default' : voice.micDeviceId}
            allowed={voice.microphoneAllowed}
          />
        </div>
      }
    >
      <div className="flex flex-col items-center gap-3.5 px-4 py-5">
        <WakeChips phrases={phrases} armed={armed} heard={heard} />
        <Sample />
      </div>
    </PreviewStage>
  );
}
