export interface SpeakOptions {
  voiceUri: string;
  rate: number;
  onStart: () => void;
  onBoundary: () => void;
  onEnd: () => void;
  /** Words that follow (an answer still being made): asked for after those given are said; null when there are no more. */
  more?: () => Promise<string | null>;
}

/** Picks the configured voice, else an installed local en-US voice, else the browser default. */
export function pickVoice(
  voices: readonly SpeechSynthesisVoice[],
  voiceUri: string,
): SpeechSynthesisVoice | null {
  if (voiceUri) {
    const exact = voices.find((voice) => voice.voiceURI === voiceUri);
    if (exact) return exact;
  }
  const english = voices.filter((voice) => voice.lang.toLowerCase().startsWith('en-us'));
  return (
    english.find((voice) => voice.localService && /natural|online/i.test(voice.name)) ??
    english.find((voice) => voice.localService) ??
    english[0] ??
    null
  );
}

/** Web speechSynthesis with the installed Windows voices; interruptible (spec 4.2). */
export class Speaker {
  private active: SpeechSynthesisUtterance | null = null;
  private endHandler: (() => void) | null = null;
  /** Counts the cancels: a reply that waited for the voices does not speak after one. */
  private generation = 0;
  /** The end callback of a reply that waits for the voices: a cancel calls it. */
  private waitingEnd: (() => void) | null = null;

  get speaking(): boolean {
    return this.active !== null;
  }

  voices(): Promise<SpeechSynthesisVoice[]> {
    const synth = window.speechSynthesis;
    const now = synth.getVoices();
    if (now.length > 0) return Promise.resolve(now);
    return new Promise((resolve) => {
      const done = (): void => {
        synth.removeEventListener('voiceschanged', done);
        resolve(synth.getVoices());
      };
      synth.addEventListener('voiceschanged', done);
      window.setTimeout(done, 1500);
    });
  }

  async speak(text: string, options: SpeakOptions): Promise<void> {
    this.cancel();
    const clean = text.replace(/\s+/g, ' ').trim();
    if (clean.length === 0) return;
    // The Linux webview (WebKitGTK) has no speech synthesis: the reply ends unspoken.
    if (typeof window.speechSynthesis === 'undefined') {
      options.onEnd();
      return;
    }

    const synth = window.speechSynthesis;
    const generation = this.generation;
    this.waitingEnd = options.onEnd;
    const voice = pickVoice(await this.voices(), options.voiceUri);
    // Cancelled, or replaced, while the voices were listed: the cancel already reported its end.
    if (generation !== this.generation) return;
    this.waitingEnd = null;
    this.endHandler = options.onEnd;

    const finish = (): void => {
      this.active = null;
      this.endHandler = null;
      options.onEnd();
    };
    const say = (words: string, first: boolean): void => {
      const utterance = new SpeechSynthesisUtterance(words);
      if (voice) {
        utterance.voice = voice;
        utterance.lang = voice.lang;
      } else {
        utterance.lang = 'en-US';
      }
      utterance.rate = Math.min(2, Math.max(0.5, options.rate));
      if (first) utterance.onstart = () => options.onStart();
      utterance.onboundary = () => options.onBoundary();
      const next = (): void => {
        if (options.more === undefined) {
          finish();
          return;
        }
        // The utterance stays the one at hand while the next words come, so that a cancel ends it.
        void options.more().then((words) => {
          // A cancel has told the end already.
          if (generation !== this.generation) return;
          const following = words?.replace(/\s+/g, ' ').trim();
          if (following) say(following, false);
          else finish();
        });
      };
      utterance.onend = next;
      utterance.onerror = next;
      this.active = utterance;
      synth.speak(utterance);
    };
    say(clean, true);
  }

  /**
   * Stops speaking at once, also a reply that still waits for the voices. The end callback of the
   * interrupted reply still fires once.
   */
  cancel(): void {
    this.generation += 1;
    const utterance = this.active;
    const handler = this.endHandler;
    const waiting = this.waitingEnd;
    this.active = null;
    this.endHandler = null;
    this.waitingEnd = null;
    if (utterance) {
      utterance.onend = null;
      utterance.onerror = null;
      window.speechSynthesis.cancel();
    }
    handler?.();
    waiting?.();
  }
}
