/**
 * The Rust app never hears with Vosk, which only wakes it, and a fallback that stands in can still be chosen.
 */
import { cleanup, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { DictationSection } from '@renderer/settings/sections/DictationSection';
import { RecognitionGroup } from '@renderer/settings/sections/voice/RecognitionGroup';
import {
  clearToasts,
  makeModel,
  makeSpeech,
  makeView,
  readyPack,
  renderWithController,
  startController,
} from './support';

beforeEach(() => vi.stubEnv('VITE_NATIVE', '1'));
afterEach(() => {
  vi.unstubAllEnvs();
  clearToasts();
});

describe('speech recognition in the Rust app', () => {
  it('does not offer the wake word’s model to dictation', async () => {
    const h = await startController({
      speech: makeSpeech(),
      handlers: { 'voice:modelStatus': () => makeModel({ state: 'ready' }) },
    });
    renderWithController(<DictationSection />, h.controller);
    expect(
      await screen.findByText(
        'Dictation needs speech recognition and none is ready yet. Download Whisper under Voice.',
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/offline model/)).not.toBeInTheDocument();
    h.stop();
  });

  it('counts the listening model, which reads English dictation without Whisper', async () => {
    const h = await startController({ speech: { ...makeSpeech(), listening: true } });
    renderWithController(<DictationSection />, h.controller);
    expect(screen.queryByText(/none is ready yet/)).not.toBeInTheDocument();
    h.stop();
  });

  it('reads dictation on this PC when Azure hears the bar', async () => {
    const view = makeView((v) => {
      v.voice.sttEngine = 'azure';
      v.ai.useAzureSpeech = true;
      v.ai.speechRegion = 'westeurope';
      v.secrets.speechKey = '\u2022\u2022\u2022\u20221a2b';
    });
    // Azure hears the bar only: dictation still needs the listening model or Whisper here.
    const without = await startController({ view, speech: makeSpeech() });
    renderWithController(<DictationSection />, without.controller);
    expect(await screen.findByText(/none is ready yet/)).toBeInTheDocument();
    without.stop();
    cleanup();

    for (const speech of [
      { ...makeSpeech(), listening: true },
      makeSpeech({ 'whisper-base': readyPack('whisper-base') }),
    ]) {
      const h = await startController({ view, speech });
      renderWithController(<DictationSection />, h.controller);
      expect(screen.queryByText(/none is ready yet/)).not.toBeInTheDocument();
      h.stop();
      cleanup();
    }
  });

  it('keeps the choice that was saved, and takes the stand-in when it is picked', async () => {
    const user = userEvent.setup();
    const h = await startController({
      view: makeView((view) => {
        view.voice.whisperModel = 'small';
      }),
      speech: makeSpeech({ 'whisper-base': readyPack('whisper-base') }),
    });
    renderWithController(<RecognitionGroup />, h.controller);
    expect(screen.getByRole('radio', { name: 'Whisper accurate' })).toBeChecked();
    expect(
      screen.getByText('Whisper fast is used until Whisper accurate is downloaded.'),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('radio', { name: 'Whisper fast' }));
    expect(h.inputsOf('settings:update')).toContainEqual({ voice: { whisperModel: 'base' } });
    h.stop();
  });
});
