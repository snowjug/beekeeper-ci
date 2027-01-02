import { screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { describeWakeHint } from '@renderer/onboarding/wakeHint';
import type { LlmStatus } from '@shared/ipc/areas/llm.contract';
import { button, goTo, heading, renderApp, stubCanvas } from './appHarness';
import { createFakeBridge, settingsView } from './testUtils';

stubCanvas();

const SMART: LlmStatus = {
  chosen: null,
  acts: false,
  confirm: 'ask',
  localOnly: false,
  local: { state: 'missing', receivedBytes: 0, totalBytes: 1_834_000_000 },
  ollama: [],
};

function nativeBridge() {
  const fake = createFakeBridge();
  fake.handle('llm:status', () => SMART);
  fake.handle('llm:use', () => ({ ...SMART, chosen: 'off' }));
  return fake;
}

describe('the first-run screens of the Rust app', () => {
  beforeEach(() => {
    vi.stubEnv('VITE_NATIVE', '1');
  });
  afterEach(() => {
    vi.unstubAllEnvs();
  });

  it('offer nothing that it cannot do: no small-model recognition, no settings window', async () => {
    const { user } = renderApp({ fake: nativeBridge() });
    await heading('Meet Beekeeper');
    expect(screen.getByText('Voice & text commands')).toBeInTheDocument();
    expect(screen.getByText('English, Hindi & Hinglish')).toBeInTheDocument();
    expect(screen.getByText('Circle to Search')).toBeInTheDocument();

    await goTo(user, 'language');
    expect(screen.getByText('Hindi, English and Hinglish.')).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: /Best/ })).toBeInTheDocument();
    expect(screen.queryByRole('radio', { name: /Light/ })).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Skip for now' }));
    await heading(/make it smart/i);
    await user.click(await screen.findByRole('radio', { name: 'Off' }));
    await user.click(await screen.findByRole('button', { name: 'Continue' }));
    await heading(/try your microphone/i);
    expect(
      screen.getByText(
        'Your audio never leaves this PC unless you enable Azure speech or add a Groq or Gemini key.',
      ),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Skip for now' }));
    await heading(/anywhere/i);
    expect(screen.getByText('Circle to Search')).toBeInTheDocument();
    expect(
      screen.getByText('Turning it on downloads the small offline model.'),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Settings >/)).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Continue' }));
    await heading(/all set/i);
    expect(screen.getByText('Circle to Search')).toBeInTheDocument();
    expect(screen.getByText('Off — built-in commands only')).toBeInTheDocument();
    expect(screen.getByText('Say “help” to see what you can ask.')).toBeInTheDocument();
  });

  it('download the speech packs although the Electron app had chosen the small model', async () => {
    const fake = nativeBridge();
    fake.handle('settings:get', () => settingsView({ voice: { sttEngine: 'offline' } }));
    const { user } = renderApp({ fake });
    await goTo(user, 'language');
    await user.click(button('Download'));
    await waitFor(() => expect(fake.inputsOf('speech:ensurePack')).not.toEqual([]));
    expect(fake.inputsOf('voice:modelEnsure')).toEqual([]);
  });

  it('say how to get a model that is missing after the wake word was turned on', () => {
    expect(describeWakeHint({ wakeWord: true, modelReady: false, worker: null })?.text).toBe(
      'The small offline model is missing: turn this off and on to download it.',
    );
  });

  it('say that the bar has the microphone while the wake word is paused, not the battery', () => {
    const paused = { wakeWord: true, modelReady: true, worker: { state: 'paused' as const } };
    expect(describeWakeHint(paused)?.text).toBe(
      'Paused while the bar or dictation has the microphone.',
    );
  });
});
