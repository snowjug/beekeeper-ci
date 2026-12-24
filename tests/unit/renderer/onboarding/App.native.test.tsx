import { screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { describeWakeHint } from '@renderer/onboarding/wakeHint';
import { goTo, heading, renderApp, stubCanvas } from './appHarness';

stubCanvas();

describe('the first-run screens of the Rust app', () => {
  beforeEach(() => {
    vi.stubEnv('VITE_NATIVE', '1');
  });
  afterEach(() => {
    vi.unstubAllEnvs();
  });

  it('offer nothing that it cannot do: no Circle to Search, no small-model recognition, no settings window', async () => {
    const { user } = renderApp();
    await heading('Meet Beekeeper');
    expect(screen.getByText('Voice & text commands')).toBeInTheDocument();
    expect(screen.getByText('English commands, Hindi dictation')).toBeInTheDocument();
    expect(screen.queryByText('Circle to Search')).not.toBeInTheDocument();

    await goTo(user, 'language');
    expect(
      screen.getByText('Commands are read in English; dictation also types Hindi.'),
    ).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: /Best/ })).toBeInTheDocument();
    expect(screen.queryByRole('radio', { name: /Light/ })).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Skip for now' }));
    await heading(/try your microphone/i);
    await user.click(screen.getByRole('button', { name: 'Skip for now' }));
    await heading(/anywhere/i);
    expect(screen.queryByText('Circle to Search')).not.toBeInTheDocument();
    expect(
      screen.getByText('Turning it on downloads the small offline model.'),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Settings >/)).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Continue' }));
    await heading(/all set/i);
    expect(screen.queryByText('Circle to Search')).not.toBeInTheDocument();
    expect(screen.getByText('Say “help” to see what you can ask.')).toBeInTheDocument();
  });

  it('say how to get a model that is missing after the wake word was turned on', () => {
    expect(describeWakeHint({ wakeWord: true, modelReady: false, worker: null })?.text).toBe(
      'The small offline model is missing: turn this off and on to download it.',
    );
  });

  it('say that the bar has the microphone while the wake word is paused, not the battery', () => {
    const paused = { wakeWord: true, modelReady: true, worker: { state: 'paused' as const } };
    expect(describeWakeHint(paused)?.text).toBe('Paused while the bar is open.');
  });
});
