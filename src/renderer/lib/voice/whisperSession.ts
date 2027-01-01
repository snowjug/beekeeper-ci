import type { TranscribeResult } from '@shared/ipc/types';
import { isJunkRequest, isNotSpeech } from '@shared/speech/junk';
import { concatChunks, normalizeLevel, resampleTo16k, WHISPER_RATE } from './audio';
import type { RecognitionHandlers } from './recognizer';

/** Whisper sometimes "hears" these when it is given audio without real speech. */
const PHANTOMS = new Set([
  'you',
  'thank you',
  'thanks',
  'thanks for watching',
  'thank you for watching',
  'bye',
  'okay',
  'ok',
  '.',
  'धन्यवाद',
  'शुक्रिया',
  'thank you very much',
]);

/**
 * What may be said as the answer to a question although a burst of noise is taken for it too, and the least speech that it
 * takes to say: a capture with less than that was the noise, and not those words said (a blip is not a word). "okay" is kept
 * whatever the speech was (c-cor 062026 F5). What a question about what a note or a message should say is answered with
 * ("thank you", "bye") is kept when there was as much speech as the words take, 0.2 s for each. "you", the endings of videos
 * and a full stop are not on it: nobody answers with them, and they are what noise is taken for most.
 */
const PLAUSIBLE_ANSWERS: ReadonlyMap<string, number> = new Map([
  ['okay', 0],
  ['ok', 0],
  ['thank you', 0.4],
  ['thanks', 0.2],
  ['thank you very much', 0.8],
  ['bye', 0.2],
  ['धन्यवाद', 0.2],
  ['शुक्रिया', 0.2],
]);

/** A phantom phrase after less speech than this is noise, and not a request. */
const SHORT_SPEECH_SECONDS = 1.2;

/**
 * Whether the words are what Whisper makes of noise. `answering`: they were asked for as the answer to a question, where the
 * replies that noise is taken for too are what was said when there was speech enough to say them (`speechSeconds`: how much
 * of the capture was speech; a capture of which that is not known has enough).
 */
export function isPhantomTranscript(
  text: string,
  answering = false,
  speechSeconds = Number.POSITIVE_INFINITY,
): boolean {
  const normalized = text
    .toLowerCase()
    .replace(/[\s.!?,।]+$/g, '')
    .replace(/^[\s.!?,।]+/g, '')
    .trim();
  if (normalized === '') return true;
  const least = answering ? PLAUSIBLE_ANSWERS.get(normalized) : undefined;
  if (least !== undefined) return speechSeconds < least;
  if (PHANTOMS.has(normalized)) return true;
  return /^[[(].*[\])]$/.test(normalized);
}

/** Longest recording sent for recognition (the main process accepts 60 s). */
const MAX_SECONDS = 58;
/** A longer one is not read ahead at its pauses: reading it twice would cost more than the wait saves. */
const MAX_AHEAD = 10;
/** Shorter recordings cannot contain a command. */
const MIN_SECONDS = 0.25;
/** The least loudness that the end-of-speech detector takes for speech (`vad.ts`). */
const SPEECH_RMS = 0.012;

function rms(samples: Float32Array): number {
  let sum = 0;
  for (const sample of samples) sum += sample * sample;
  return samples.length === 0 ? 0 : Math.sqrt(sum / samples.length);
}

export type Transcribe = (samples: Float32Array<ArrayBuffer>) => Promise<TranscribeResult>;

/**
 * One utterance of Whisper recognition. Whisper decodes a finished recording (it has no streaming
 * mode), so this session buffers the microphone and sends everything when the utterance ends.
 */
export class WhisperRecognitionSession {
  private readonly chunks: Float32Array<ArrayBuffer>[] = [];
  private rate: number = WHISPER_RATE;
  private seconds = 0;
  private result = '';
  private closed = false;
  /** What was read ahead at a pause, with the speech counted and the chunks fed until then. */
  private ahead: { speech: number; chunks: number; reading: Promise<TranscribeResult> } | null =
    null;
  private reading = false;

  constructor(
    private readonly transcribe: Transcribe,
    private readonly handlers: RecognitionHandlers,
    /** Seconds of the utterance that were actual speech (from the voice activity detector). */
    private readonly speechSeconds: () => number = () => Number.POSITIVE_INFINITY,
    private readonly options: {
      /** The words are the answer to a question that a task asked, which is not a request. */
      answering?: boolean;
      /** Resolves once it is known whether a question was asked: `answering` holds from then. */
      known?: () => Promise<unknown>;
      /** The loudness above which the end-of-speech detector takes a sound for speech. */
      threshold?: () => number;
      /** False: nothing is read at a pause, as what is read is sent to a paid service. */
      readAhead?: boolean;
    } = {},
  ) {}

  /** The final text (empty until `finish` ran): Whisper has no live partial results. */
  get text(): string {
    return this.result;
  }

  feed(samples: Float32Array, sampleRate: number): void {
    if (this.closed || this.seconds >= MAX_SECONDS) return;
    this.rate = sampleRate;
    this.chunks.push(samples.slice());
    this.seconds += samples.length / sampleRate;
  }

  /**
   * The speaker paused: what was said is read now, while the silence that ends the utterance goes on. `finish` takes it
   * when nothing more was said. One at a time, so that a sentence with pauses never queues readings before the last one.
   */
  anticipate(): void {
    if (this.options.readAhead === false) return;
    const speech = this.speechSeconds();
    if (this.closed || this.reading || !Number.isFinite(speech) || this.seconds > MAX_AHEAD) return;
    const audio = this.audio();
    if (audio === null) return;
    this.reading = true;
    const reading = this.transcribe(audio);
    // A failure is told by `finish`, if it takes this reading.
    void reading.then(
      () => (this.reading = false),
      () => (this.reading = false),
    );
    this.ahead = { speech, chunks: this.chunks.length, reading };
  }

  async finish(): Promise<string> {
    if (this.closed) return this.result;
    const ahead =
      this.ahead !== null && this.nothingSaidSince(this.ahead) ? this.ahead.reading : null;
    const audio = ahead === null ? this.audio() : null;
    this.chunks.length = 0;
    this.ahead = null;
    const reading = ahead ?? (audio === null ? null : this.transcribe(audio));
    if (reading === null) return '';
    try {
      const { text } = await reading;
      await this.options.known?.();
      const clean = text.trim();
      const speech = this.speechSeconds();
      // Sounds, subtitle lines and words in a loop are no speech. A request that noise is taken for ("thank you", "you") is dropped however long the noise was; an answer to a question keeps such a
      // phrase when there was speech enough to say it.
      const dropped =
        this.options.answering === true
          ? isNotSpeech(clean) ||
            (isPhantomTranscript(clean, true, speech) && speech < SHORT_SPEECH_SECONDS)
          : isJunkRequest(clean);
      this.result = dropped ? '' : clean;
    } catch (error) {
      this.handlers.onError(error instanceof Error ? error.message : 'Recognition failed.');
      this.result = '';
    }
    return this.result;
  }

  close(): void {
    this.closed = true;
    this.chunks.length = 0;
    this.ahead = null;
  }

  /**
   * Whether nothing was said after a reading ahead: the detector counted no more speech, and no chunk fed since is loud
   * enough for speech (the detector looks between chunks, so it can miss one).
   */
  private nothingSaidSince(ahead: { speech: number; chunks: number }): boolean {
    const threshold = this.options.threshold?.() ?? SPEECH_RMS;
    return (
      ahead.speech === this.speechSeconds() &&
      this.chunks.slice(ahead.chunks).every((chunk) => rms(chunk) <= threshold)
    );
  }

  /** What was fed, as Whisper takes it; null when it is too short to hold a command. */
  private audio(): Float32Array<ArrayBuffer> | null {
    const audio = normalizeLevel(resampleTo16k(concatChunks(this.chunks), this.rate));
    return audio.length < MIN_SECONDS * WHISPER_RATE ? null : audio;
  }
}
