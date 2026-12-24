/**
 * A listening that the Rust app does itself (`voice:listen`): its microphone, its recogniser and its end of speech. To
 * the bar's voice loop it is a microphone (the level, for the orb) and a recogniser (the words as they come).
 */
import type { ListenMode, VoiceHeard } from '@shared/ipc/areas/listen.contract';
import type { Bridge } from '@shared/ipc/bridge';
import type { MicSession } from './mic';
import type { RecognitionHandlers } from './recognizer';

/** The longest wait for the final words after their end was asked for. */
const FINISH_MS = 10_000;

export interface NativeRecognition {
  readonly text: string;
  feed(samples: Float32Array, sampleRate: number): void;
  finish(): Promise<string>;
  close(): void;
}

export interface NativeListening {
  /** The level that the app hears. It gives the page no samples, and `stop` gives up a listening with no recogniser yet. */
  readonly mic: MicSession;
  /** The words as they come, told to `handlers`; `finish` asks for their end and gives the final ones. */
  recognition(handlers: RecognitionHandlers): NativeRecognition;
  /**
   * `onSpeech` at the first words; `onEnd` once the app has what was said, or nothing (`null`), or why it failed: at once
   * when that happened already. What was heard before is told to the recogniser's handlers first.
   */
  watch(onSpeech: () => void, onEnd: (failed: string | null) => void): void;
  /** Whether the app ended without hearing anything. */
  heardNothing(): boolean;
  /** Why the app could not hear; null unless it failed. */
  failure(): string | null;
}

/** A microphone of the page's, at 16 kHz, that a listening takes as its ears: the one a voice cut an answer on. */
export interface PageMic {
  /** What it heard of it already; frames that come while the app is asked are added to it. */
  heard: readonly Float32Array[];
  mic: MicSession;
}

/**
 * Asks the app to listen; null when it does not, and the page listens itself. With `from`, the app hears the page's
 * microphone instead of its own: what was heard already, then each frame as it comes, until the listening is stopped.
 */
export async function listenNatively(
  bridge: Bridge<'assistant'>,
  mode: ListenMode,
  signal?: AbortSignal,
  from?: PageMic,
): Promise<NativeListening | null> {
  signal?.throwIfAborted();
  // What the app heard can come before its answer to the request does.
  const early: VoiceHeard[] = [];
  let take = (event: VoiceHeard): void => {
    early.push(event);
  };
  const off = bridge.on('voice:heard', (event) => take(event));
  // Given up while it is asked for: nothing is kept for nobody.
  const drop = (): void => {
    off();
    early.length = 0;
    take = () => undefined;
  };
  signal?.addEventListener('abort', drop, { once: true });
  const first = from?.heard.length ?? 0;
  let answer: { session: number } | null = null;
  try {
    const audio = from?.heard.flatMap((frame) => Array.from(frame)).slice(0, 80_000);
    answer = await bridge.invoke('voice:listen', audio ? { mode, audio } : { mode });
  } catch {
    // An app that does not listen itself yet.
  }
  signal?.removeEventListener('abort', drop);
  if (answer === null) {
    off();
    signal?.throwIfAborted();
    return null;
  }
  const { session } = answer;
  const endListen = (submit: boolean): void => {
    void bridge.invoke('voice:endListen', { session, submit }).catch(() => undefined);
  };

  let level = 0;
  let text = '';
  let ended = false;
  let nothing = false;
  let failure: string | null = null;
  let spoke = false;
  let closed = false;
  let owned = false;
  let handlers: RecognitionHandlers | null = null;
  let onSpeech: (() => void) | null = null;
  let onEnd: ((failed: string | null) => void) | null = null;
  let finished: ((words: string) => void) | null = null;

  const giveUp = (): void => {
    if (ended || closed) return;
    closed = true;
    off();
    endListen(false);
    finished?.('');
  };

  const end = (): void => {
    ended = true;
    off();
    finished?.(text);
    onEnd?.(failure);
  };

  const words = (said: string): void => {
    text = said;
    handlers?.onText(said);
    if (said !== '' && !spoke) {
      spoke = true;
      onSpeech?.();
    }
  };

  take = (event) => {
    if (event.session !== session || ended || closed) return;
    switch (event.kind) {
      case 'level':
        level = Math.min(1, Math.max(0, event.level));
        return;
      case 'partial':
        words(event.text);
        return;
      case 'final':
        words(event.text);
        end();
        return;
      case 'nothing':
        nothing = true;
        text = '';
        end();
        return;
      case 'failed':
        failure = event.message;
        text = '';
        handlers?.onError(event.message);
        end();
        return;
    }
  };
  for (const event of early.splice(0)) take(event);

  // Given up while the app was asked: nothing is heard for nobody.
  if (signal?.aborted) {
    giveUp();
    signal.throwIfAborted();
  }

  if (from) {
    const feed = (samples: Float32Array): void => {
      const audio = Array.from(samples);
      void bridge.invoke('voice:feed', { session, audio }).catch(() => undefined);
    };
    // What came while the app was asked, then each frame as it comes.
    from.heard.slice(first).forEach(feed);
    from.mic.onSamples(feed);
  }

  return {
    mic: {
      sampleRate: 16_000,
      readLevel: () => level,
      onSamples: () => undefined,
      stop: () => {
        from?.mic.stop();
        // With a recogniser, its `finish` or `close` ends it: the words are still wanted after the microphone is let go.
        if (!owned) giveUp();
      },
    },
    recognition(next) {
      owned = true;
      handlers = next;
      return {
        get text() {
          return text;
        },
        feed: () => undefined,
        finish: () => {
          if (ended || closed) return Promise.resolve(text);
          return new Promise<string>((resolve) => {
            const timer = setTimeout(() => {
              finished = null;
              giveUp();
              resolve('');
            }, FINISH_MS);
            finished = (said) => {
              finished = null;
              clearTimeout(timer);
              resolve(said);
            };
            endListen(true);
          });
        },
        close: giveUp,
      };
    },
    watch(speech, done) {
      onSpeech = speech;
      onEnd = done;
      if (text !== '') handlers?.onText(text);
      if (failure !== null) handlers?.onError(failure);
      if (spoke) speech();
      if (ended) done(failure);
    },
    heardNothing: () => ended && nothing,
    failure: () => failure,
  };
}
