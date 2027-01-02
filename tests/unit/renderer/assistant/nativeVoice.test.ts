/** The bar in the Rust app (native/), which listens itself: the page shows what it hears and takes its words. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { VoiceHeard } from '@shared/ipc/areas/listen.contract';
import type { VoiceReply } from '@renderer/assistant/controller';
import type { LiveLoop, LiveLoopHandlers } from '@renderer/assistant/live/loop';
import { useAssistantStore } from '@renderer/assistant/store';
import { createVoiceSystem, type VoiceSystem } from '@renderer/assistant/voice/system';
import type { MicSession, OpenMicOptions } from '@renderer/lib/voice/mic';
import { listenNatively } from '@renderer/lib/voice/nativeListening';
import { createBridge, VIEW, type Handler } from './support';
import {
  fakeMic,
  installFrames,
  installSpeechSynthesis,
  modelStatus,
  settingsWith,
  settle,
  speechState,
  ZIRA,
} from './voiceSupport';

const hoisted = vi.hoisted(() => ({
  openMic: vi.fn<(deviceId: string, options?: OpenMicOptions) => Promise<MicSession>>(),
}));
vi.mock('@renderer/lib/nativeApp', () => ({ inNativeApp: () => true }));
vi.mock('@renderer/lib/voice/mic', async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  openMic: hoisted.openMic,
}));
vi.mock('@renderer/assistant/voice/earcons', () => ({
  Earcons: class {
    play = vi.fn();
    dispose = vi.fn();
  },
}));
// A reply that is said stays being said: its clip never ends.
vi.mock('@renderer/lib/voice/player', () => ({
  SpeechPlayer: class {
    enqueue = () => new Promise<void>(() => undefined);
    stop = vi.fn();
    dispose = () => Promise.resolve();
  },
}));

const store = () => useAssistantStore.getState();
const PUSH_TO_TALK = settingsWith((view) => {
  view.voice.pushToTalk = true;
});

let system: VoiceSystem | null = null;

interface BootOptions {
  settings?: typeof VIEW;
  handlers?: Record<string, Handler>;
  live?: (handlers: LiveLoopHandlers) => LiveLoop;
}

/** The voice system on a fake Rust app: its listenings are numbered from 1. */
async function boot(options: BootOptions = {}) {
  const frames = installFrames();
  installSpeechSynthesis([ZIRA]);
  let listenings = 0;
  const fake = createBridge({
    'speech:status': () => speechState(['whisper-small', 'supertonic-3']),
    'voice:modelStatus': () => modelStatus('missing'),
    'voice:listen': () => ({ session: ++listenings }),
    'voice:endListen': () => undefined,
    'assistant:awaitsAnswer': () => false,
    'glow:set': () => undefined,
    'voice:micActive': () => undefined,
    'speech:preload': () => undefined,
    ...options.handlers,
  });
  store().setSettings(options.settings ?? VIEW);
  const submit = vi.fn<
    (text: string, superseded: () => boolean, live?: boolean) => Promise<VoiceReply>
  >(() => Promise.resolve({ speech: null }));
  const dismiss = vi.fn<() => void>();
  const leave = vi.fn<() => void>();
  system = createVoiceSystem({
    bridge: fake.bridge,
    submit,
    answer: () => Promise.resolve(true),
    dismiss,
    leave,
    ...(options.live ? { live: options.live } : {}),
  });
  await settle();
  const hears = async (event: VoiceHeard): Promise<void> => {
    fake.emit('voice:heard', event);
    await settle();
  };
  const listen = async (source: 'hotkey' | 'wake' = 'hotkey'): Promise<void> => {
    fake.emit('assistant:show', { listen: true, source });
    await system?.hooks.startListening(source);
    await settle();
  };
  const sent = (channel: string) => fake.inputsOf(channel);
  return { system, fake, frames, submit, dismiss, leave, hears, listen, sent };
}

/** A live conversation that starts, or not, and keeps what the voice system hears from it. */
function fakeLive(starts: boolean) {
  let on = false;
  const heard: { handlers?: LiveLoopHandlers } = {};
  const loop = {
    active: () => on,
    start: vi.fn<LiveLoop['start']>(() => {
      on = starts;
      return Promise.resolve(
        starts ? { ok: true } : { ok: false, reason: 'failed', kind: 'network' },
      );
    }),
    stop: vi.fn(() => {
      on = false;
    }),
    dispose: vi.fn(),
  };
  const make = (handlers: LiveLoopHandlers): LiveLoop => {
    heard.handlers = handlers;
    return loop;
  };
  return { loop, make, heard };
}

beforeEach(() => {
  hoisted.openMic.mockReset();
  hoisted.openMic.mockImplementation(() => Promise.resolve(fakeMic().session));
  store().reset();
});

afterEach(() => {
  system?.dispose();
  system = null;
  vi.unstubAllGlobals();
});

describe('listening in the Rust app', () => {
  it('shows the words as they come and sends the final ones once', async () => {
    const bed = await boot();
    await bed.listen();
    expect(bed.sent('voice:listen')).toEqual([{ mode: 'command' }]);
    expect(hoisted.openMic).not.toHaveBeenCalled();
    expect(store().listening).toBe(true);

    await bed.hears({ session: 1, kind: 'level', level: 0.2 });
    await bed.hears({ session: 1, kind: 'partial', text: 'open you' });
    bed.frames.run(2);
    expect(store().transcript.partial).toBe('open you');
    expect(bed.system.levelRef.current).toBeGreaterThan(0);
    // Another listening's words are not this one's.
    await bed.hears({ session: 7, kind: 'partial', text: 'shut down' });
    expect(store().transcript.partial).toBe('open you');

    await bed.hears({ session: 1, kind: 'final', text: 'open youtube in brave', lang: 'en' });
    expect(bed.submit).toHaveBeenCalledTimes(1);
    expect(bed.submit.mock.calls[0]?.[0]).toBe('open youtube in brave');
    expect(store().listening).toBe(false);
    expect(bed.sent('voice:endListen')).toEqual([]);
    expect(bed.sent('glow:set')).toEqual([{ active: true }, { active: false }]);
  });

  it('listens for what follows a request that the wake word began, without the wake word', async () => {
    const bed = await boot();
    await bed.listen('wake');
    await bed.hears({ session: 1, kind: 'final', text: 'what is up', lang: 'en' });
    expect(bed.submit).toHaveBeenCalledTimes(1);
    expect(bed.sent('voice:listen')).toHaveLength(2);
    expect(store().listening).toBe(true);

    // A silence does not end it; a goodbye does, and is no request, though "bye" alone is taken for noise elsewhere.
    await bed.hears({ session: 2, kind: 'nothing' });
    expect(bed.sent('voice:listen')).toHaveLength(3);
    await bed.hears({ session: 3, kind: 'final', text: 'Bye.', lang: 'en' });
    expect(bed.submit).toHaveBeenCalledTimes(1);
    expect(bed.sent('voice:listen')).toHaveLength(3);
    expect(store().listening).toBe(false);
    expect(store().conversation).toBe(false);
  });

  it('goes on as a live conversation with a question of the wake word, and closes the bar at its end', async () => {
    const live = fakeLive(true);
    const bed = await boot({ live: live.make });
    bed.submit.mockImplementation((_text, _superseded, offered) =>
      Promise.resolve(offered ? { speech: null, live: true } : { speech: null }),
    );
    await bed.listen('wake');
    await bed.hears({ session: 1, kind: 'final', text: 'why is the sky blue', lang: 'en' });
    expect(live.loop.start).toHaveBeenCalledWith('default', 'why is the sky blue');
    expect(bed.submit).toHaveBeenCalledTimes(1);
    expect(store().conversation).toBe(false);
    // The app listens no more: the live conversation's microphone is the page's.
    expect(bed.sent('voice:listen')).toHaveLength(1);
    live.heard.handlers?.onEnded('ended', null);
    expect(bed.leave).toHaveBeenCalledTimes(1);
  });

  it('asks a question turn by turn where the live conversation cannot start', async () => {
    const live = fakeLive(false);
    const bed = await boot({ live: live.make });
    bed.submit.mockImplementation((_text, _superseded, offered) =>
      Promise.resolve(offered ? { speech: null, live: true } : { speech: null }),
    );
    await bed.listen('wake');
    await bed.hears({ session: 1, kind: 'final', text: 'why is the sky blue', lang: 'en' });
    expect(bed.submit.mock.calls.map((call) => call[2])).toEqual([true, undefined]);
    expect(store().conversation).toBe(true);
    // The next question is not offered to it again.
    await bed.hears({ session: 2, kind: 'final', text: 'and why at night is it dark', lang: 'en' });
    expect(live.loop.start).toHaveBeenCalledTimes(1);
  });

  it('is over when the live conversation is stopped as it starts', async () => {
    const live = fakeLive(false);
    live.loop.start.mockImplementation(() =>
      Promise.resolve({ ok: false, reason: 'stopped', kind: null }),
    );
    const bed = await boot({ live: live.make });
    bed.submit.mockImplementation(() => Promise.resolve({ speech: null, live: true }));
    await bed.listen('wake');
    await bed.hears({ session: 1, kind: 'final', text: 'why is the sky blue', lang: 'en' });
    expect(bed.submit).toHaveBeenCalledTimes(1);
    expect(store().conversation).toBe(false);
    expect(bed.sent('voice:listen')).toHaveLength(1);
  });

  it('listens on after the wake word opened the bar for nothing, and closes it half a minute later', async () => {
    const bed = await boot();
    await bed.listen('wake');
    await bed.hears({ session: 1, kind: 'nothing' });
    expect(bed.submit).not.toHaveBeenCalled();
    expect(bed.sent('voice:listen')).toHaveLength(2);
    expect(bed.leave).not.toHaveBeenCalled();

    const clock = vi.spyOn(Date, 'now').mockReturnValue(Date.now() + 31_000);
    await bed.hears({ session: 2, kind: 'nothing' });
    await settle();
    clock.mockRestore();
    expect(bed.leave).toHaveBeenCalledTimes(1);
  });

  it('gives a stop to the app, which then sends nothing', async () => {
    const bed = await boot();
    await bed.listen();
    bed.system.hooks.stopListening(false);
    await settle();
    expect(bed.sent('voice:endListen')).toEqual([{ session: 1, submit: false }]);
    await bed.hears({ session: 1, kind: 'final', text: 'open notepad', lang: 'en' });
    expect(bed.submit).not.toHaveBeenCalled();
    expect(store().listening).toBe(false);
  });

  it('says why the app could not hear, and nothing else', async () => {
    const bed = await boot();
    await bed.listen();
    await bed.hears({ session: 1, kind: 'failed', message: 'The microphone is gone.' });
    expect(store().notice?.text).toContain('The microphone is gone.');
    expect(bed.submit).not.toHaveBeenCalled();
    expect(store().listening).toBe(false);
  });

  it('keeps that reason when it comes while the last words are read', async () => {
    const bed = await boot({ settings: PUSH_TO_TALK });
    await bed.listen();
    bed.system.hooks.stopListening(true);
    await settle();
    await bed.hears({ session: 1, kind: 'failed', message: 'The microphone is gone.' });
    expect(store().notice?.text).toContain('The microphone is gone.');
    expect(bed.submit).not.toHaveBeenCalled();
    expect(store().orb).toBe('idle');
  });

  it('shows the words that came before the app answered that it listens', async () => {
    let answered: (value: { session: number }) => void = () => undefined;
    const bed = await boot({
      handlers: { 'voice:listen': () => new Promise((resolve) => (answered = resolve)) },
    });
    bed.fake.emit('assistant:show', { listen: true, source: 'hotkey' });
    const starting = bed.system.hooks.startListening('hotkey');
    await settle();
    await bed.hears({ session: 1, kind: 'partial', text: 'open notepad' });
    answered({ session: 1 });
    await starting;
    await settle();
    expect(store().listening).toBe(true);
    expect(store().transcript.partial).toBe('open notepad');
  });

  it('stops hearing of a listening that was given up while it was asked for', async () => {
    let answered: (value: { session: number }) => void = () => undefined;
    const fake = createBridge({
      'voice:listen': () => new Promise((resolve) => (answered = resolve)),
      'voice:endListen': () => undefined,
    });
    const subscribed = new Set<unknown>();
    const on = fake.bridge.on.bind(fake.bridge);
    vi.spyOn(fake.bridge, 'on').mockImplementation((channel, listener) => {
      subscribed.add(listener);
      const off = on(channel, listener);
      return () => {
        subscribed.delete(listener);
        off();
      };
    });
    const abort = new AbortController();
    const listening = listenNatively(fake.bridge, 'command', abort.signal);
    const refused = expect(listening).rejects.toThrow();
    abort.abort();
    expect(subscribed.size).toBe(0);
    answered({ session: 1 });
    await refused;
    expect(fake.inputsOf('voice:endListen')).toEqual([{ session: 1, submit: false }]);
  });

  it('holds push-to-talk until the app says that the key was let go', async () => {
    const bed = await boot({ settings: PUSH_TO_TALK });
    await bed.listen();
    expect(bed.sent('voice:listen')).toEqual([{ mode: 'held' }]);
    bed.system.hooks.stopListening(true);
    await settle();
    expect(bed.sent('voice:endListen')).toEqual([{ session: 1, submit: true }]);
    expect(store().orb).toBe('thinking');
    await bed.hears({ session: 1, kind: 'final', text: 'what time is it', lang: 'en' });
    expect(bed.submit).toHaveBeenCalledTimes(1);
  });

  it('lets a pause end a push-to-talk whose key was let go before it listened', async () => {
    let answered: (value: { session: number }) => void = () => undefined;
    let asked = 0;
    const bed = await boot({
      settings: PUSH_TO_TALK,
      handlers: {
        'voice:listen': () => {
          asked += 1;
          return asked === 1 ? new Promise((resolve) => (answered = resolve)) : { session: asked };
        },
      },
    });
    bed.fake.emit('assistant:show', { listen: true, source: 'hotkey' });
    const starting = bed.system.hooks.startListening('hotkey');
    await settle();
    bed.system.hooks.stopListening(true);
    answered({ session: 1 });
    await starting;
    await settle();
    expect(bed.sent('voice:listen')).toEqual([{ mode: 'held' }, { mode: 'command' }]);
    expect(bed.sent('voice:endListen')).toEqual([{ session: 1, submit: false }]);
    expect(store().listening).toBe(true);
  });

  /** A conversation whose answer is said by the natural voice, with a microphone listening over it, which `cut` cuts. */
  async function bargeBed(second: () => unknown = () => ({ session: 2 }), wake = false) {
    const mic = fakeMic();
    hoisted.openMic.mockImplementation(() => Promise.resolve(mic.session));
    let listenings = 0;
    const fake = createBridge({
      'speech:status': () => speechState(['supertonic-3']),
      'voice:modelStatus': () => modelStatus('missing'),
      'voice:listen': () => (++listenings === 1 ? { session: 1 } : second()),
      'voice:feed': () => undefined,
      'voice:endListen': () => undefined,
      'assistant:awaitsAnswer': () => false,
      'glow:set': () => undefined,
      'voice:micActive': () => undefined,
      'speech:preload': () => undefined,
      'speech:synthesize': () => ({
        format: 'f32',
        sampleRate: 16_000,
        data: new ArrayBuffer(32),
        durationMs: 1,
        engine: 'natural',
        lang: 'en',
        elapsedMs: 1,
      }),
    });
    const hearing = new Set<unknown>();
    const on = fake.bridge.on.bind(fake.bridge);
    vi.spyOn(fake.bridge, 'on').mockImplementation((channel, listener) => {
      const off = on(channel, listener);
      if (channel !== 'voice:heard') return off;
      hearing.add(listener);
      return () => {
        hearing.delete(listener);
        off();
      };
    });
    store().setSettings(
      settingsWith((view) => {
        view.voice.ttsEngine = 'natural';
        view.voice.bargeIn = !wake;
      }),
    );
    const detector = { arm: vi.fn(), reset: vi.fn(), push: vi.fn(() => 'cut' as const) };
    const voice = createVoiceSystem({
      bridge: fake.bridge,
      submit: () => Promise.resolve({ speech: 'It is ten o clock.' }),
      answer: () => Promise.resolve(true),
      barge: {
        ring: { push: vi.fn(), slice: () => null, clear: vi.fn() },
        createDetector: () => detector,
      },
    });
    system = voice;
    await settle();
    if (wake) {
      fake.emit('assistant:show', { listen: true, source: 'wake' });
      await voice.hooks.startListening('wake');
    } else voice.toggleConversation();
    await settle();
    fake.emit('voice:heard', { session: 1, kind: 'final', text: 'what time is it', lang: 'en' });
    await settle();
    await settle();
    expect(store().speaking).toBe(true);
    const cut = (): void => mic.feed(new Float32Array(1_600).fill(0.1));
    return { mic, fake, voice, hearing, cut };
  }

  it('takes over with the app when a voice cuts an answer that the page has no model to read', async () => {
    let answered: (value: { session: number }) => void = () => undefined;
    const { mic, fake, cut } = await bargeBed(() => new Promise((resolve) => (answered = resolve)));
    cut();
    await settle();
    // Heard while the app is asked, and after it answered.
    mic.feed(new Float32Array(1_600).fill(0.2));
    answered({ session: 2 });
    await settle();
    mic.feed(new Float32Array(1_600).fill(0.3));
    await settle();
    // The page's microphone is the app's ears: what cut the answer, then every frame, each once and in order.
    const asked = fake.inputsOf('voice:listen')[1] as { audio: number[] };
    const fed = fake.inputsOf('voice:feed') as { session: number; audio: number[] }[];
    expect(fed.map((input) => input.session)).toEqual([2, 2]);
    const heard = [...asked.audio, ...fed.flatMap((input) => input.audio)];
    expect(heard).toHaveLength(4_800);
    expect([heard[0], heard[1_600], heard[3_200]].map((s) => s?.toFixed(1))).toEqual([
      '0.1',
      '0.2',
      '0.3',
    ]);
    expect(mic.stop).not.toHaveBeenCalled();
    expect(store().notice?.text ?? '').not.toContain('download');
    expect(store().conversation).toBe(true);
    expect(store().listening).toBe(true);
    fake.emit('voice:heard', { session: 2, kind: 'final', text: 'and tomorrow', lang: 'en' });
    await settle();
    expect(mic.stop).toHaveBeenCalled();
  });

  it('is talked over in a conversation of the wake word although the switch is off', async () => {
    const { fake, cut } = await bargeBed(undefined, true);
    cut();
    await settle();
    expect(fake.inputsOf('voice:listen')).toHaveLength(2);
    expect(store().speaking).toBe(false);
  });

  it('asks the app for nothing once a barge-in was stopped', async () => {
    const { fake, voice, cut } = await bargeBed();
    cut();
    voice.hooks.stopListening(false);
    await settle();
    expect(fake.inputsOf('voice:listen')).toHaveLength(1);
  });

  it('keeps nothing of a barge-in that is stopped while the app is asked', async () => {
    let answered: (value: { session: number }) => void = () => undefined;
    const { fake, voice, hearing, cut } = await bargeBed(
      () => new Promise((resolve) => (answered = resolve)),
    );
    cut();
    await settle();
    expect(fake.inputsOf('voice:listen')).toHaveLength(2);
    voice.hooks.stopListening(false);
    await settle();
    expect(hearing.size).toBe(0);
    answered({ session: 2 });
    await settle();
    expect(fake.inputsOf('voice:endListen')).toContainEqual({ session: 2, submit: false });
  });

  it('listens in the app without a Whisper model, which only its page would need', async () => {
    const bed = await boot({ handlers: { 'speech:status': () => speechState(['supertonic-3']) } });
    await bed.listen();
    expect(bed.sent('voice:listen')).toEqual([{ mode: 'command' }]);
    expect(hoisted.openMic).not.toHaveBeenCalled();
    expect(store().listening).toBe(true);
    expect(store().notice).toBeNull();
  });

  it('listens with the page where the app does not listen itself', async () => {
    const bed = await boot({
      handlers: {
        'voice:listen': () => Promise.reject(new Error('Not in the Rust app yet: voice:listen')),
      },
    });
    await bed.listen();
    expect(hoisted.openMic).toHaveBeenCalledTimes(1);
    expect(store().listening).toBe(true);
  });

  it('keeps what the app says of its reading once the request is sent', async () => {
    const mic = fakeMic();
    hoisted.openMic.mockImplementation(() => Promise.resolve(mic.session));
    const bed = await boot({
      handlers: {
        'voice:listen': () => null,
        'speech:transcribe': () => ({
          text: 'open notepad',
          notice: 'Azure Speech is not reachable, so I used on-device recognition.',
        }),
      },
    });
    // Sending a request clears the notice, as the bar does.
    bed.submit.mockImplementation(() => {
      store().setNotice(null);
      return Promise.resolve({ speech: null });
    });
    await bed.listen();
    mic.level = 0.1;
    mic.feed(new Float32Array(16_000));
    bed.frames.run(3);
    mic.level = 0;
    bed.frames.run(12);
    await settle();

    expect(bed.submit).toHaveBeenCalledTimes(1);
    expect(store().notice?.text).toContain('Azure Speech is not reachable');
  });
});
