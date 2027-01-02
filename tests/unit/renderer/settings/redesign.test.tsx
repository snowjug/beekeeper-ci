/** The settings redesign (BRIEF 15c): pages that push and pop, and the live previews. */
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MotionConfig } from 'framer-motion';
import { afterEach, describe, expect, it } from 'vitest';
import {
  electronAnswerer,
  ElectronAiPreview,
  nativeAnswerer,
} from '@renderer/settings/sections/ai/AiPreview';
import { AppearancePreview } from '@renderer/settings/sections/appearance/AppearancePreview';
import { VoicePreview } from '@renderer/settings/sections/voice/VoicePreview';
import { PageStack } from '@renderer/settings/ui/PageStack';
import type { LlmStatus } from '@shared/ipc/areas/llm.contract';
import {
  clearToasts,
  makeSpeech,
  makeView,
  readyPack,
  renderWithController,
  startController,
} from './support';

afterEach(clearToasts);

describe('PageStack', () => {
  it('keeps the page on its way out from readers and presses, and then lets it go', async () => {
    const stack = (page: string, position: number, words: string) => (
      <MotionConfig reducedMotion="never">
        <PageStack page={page} position={position}>
          <p>{words}</p>
        </PageStack>
      </MotionConfig>
    );
    const ui = render(stack('general', 1, 'First'));
    ui.rerender(stack('voice', 3, 'Second'));
    const leaving = screen.getByText('First').parentElement;
    expect(leaving).toHaveAttribute('aria-hidden', 'true');
    expect(leaving).toHaveAttribute('inert');
    const shown = screen.getByText('Second').parentElement;
    expect(shown).not.toHaveAttribute('aria-hidden');
    expect(shown).not.toHaveAttribute('inert');
    await waitFor(() => expect(screen.queryByText('First')).not.toBeInTheDocument());
  });
});

describe('Appearance preview', () => {
  it('rings the chosen theme and paints a typed accent on both looks', () => {
    render(<AppearancePreview theme="light" accent="#12ab34" />);
    expect(screen.getByTestId('look-light')).toHaveAttribute('data-chosen', 'true');
    expect(screen.getByTestId('look-dark')).toHaveAttribute('data-chosen', 'false');
    for (const look of ['look-light', 'look-dark']) {
      expect(screen.getByTestId(look).style.getPropertyValue('--bk-accent')).not.toBe('');
    }
  });
});

describe('Voice preview', () => {
  it('says why the sample cannot play until the voice pack is downloaded', async () => {
    const h = await startController();
    renderWithController(<VoicePreview />, h.controller);
    const button = screen.getByRole('button', { name: 'Hear the voice' });
    expect(button).toBeDisabled();
    expect(screen.getByText('Download the voice pack below to hear it.')).toBeInTheDocument();
    h.emit('speech:state', makeSpeech({ 'supertonic-3': readyPack('supertonic-3') }));
    await waitFor(() => expect(button).toBeEnabled());
    expect(screen.queryByText(/to hear it/)).not.toBeInTheDocument();
    h.stop();
  });

  it('lights the wake word when it is heard', async () => {
    const h = await startController({
      view: makeView((view) => {
        view.voice.wakeWord = true;
      }),
    });
    renderWithController(<VoicePreview />, h.controller);
    h.emit('voice:wakeStatus', { state: 'armed' });
    const chip = screen.getByText('“Hey Beekeeper”');
    expect(chip).toHaveAttribute('data-lit', 'false');
    const heard = { state: 'armed' as const, heardAt: Date.now() };
    h.emit('voice:wakeStatus', heard);
    await waitFor(() => expect(chip).toHaveAttribute('data-lit', 'true'));
    h.stop();
  });
});

function status(
  over: Partial<Omit<LlmStatus, 'local'>> & { local?: Partial<LlmStatus['local']> },
): LlmStatus {
  const local = { state: 'ready' as const, receivedBytes: 0, totalBytes: 100, ...over.local };
  return {
    chosen: 'local',
    acts: false,
    confirm: 'ask',
    localOnly: false,
    ollama: [],
    ...over,
    local,
  };
}

describe('AI preview', () => {
  it('says which model of the Rust app answers, and whether anything leaves the PC', () => {
    expect(nativeAnswerer(status({})).where).toBe('Ready. Nothing leaves this PC.');
    expect(
      nativeAnswerer(status({ local: { state: 'downloading', receivedBytes: 45 } })).where,
    ).toBe('Downloading: 45%.');
    expect(nativeAnswerer(status({ chosen: 'gemini' }))).toEqual({
      answer: 'Gemini answers.',
      where: 'In the cloud: your question goes to Google.',
    });
    expect(nativeAnswerer(status({ chosen: 'openai', localOnly: true })).where).toBe(
      'Kept on this PC: the cloud is not asked.',
    );
    expect(nativeAnswerer(status({ chosen: 'off' })).answer).toBe('I do the built-in commands.');
  });

  it('takes the first model of the Electron app, else Azure once set up, else commands only', () => {
    const { ai } = makeView((view) => {
      view.ai.llmProviders = [
        {
          id: 'ollama',
          label: 'Ollama',
          baseUrl: 'http://127.0.0.1:11434/v1',
          model: 'llama3.2',
          tier: 'fast',
          tools: true,
          vision: false,
          price: null,
          enabled: true,
        },
      ];
    });
    expect(electronAnswerer(ai)).toEqual({
      provider: 'ollama',
      answer: 'Ollama answers with llama3.2.',
      where: 'On this PC.',
    });
    const azure = makeView((view) => {
      view.ai.useAzureOpenAi = true;
      view.ai.openAiEndpoint = 'https://x.openai.azure.com';
      view.ai.openAiDeployment = 'gpt';
    }).ai;
    expect(electronAnswerer(azure).provider).toBe('azure');
    expect(electronAnswerer(makeView().ai).provider).toBeNull();
  });

  it('tries the model and says how long it took', async () => {
    const user = userEvent.setup();
    const h = await startController({
      view: makeView((view) => {
        view.ai.useAzureOpenAi = true;
        view.ai.openAiEndpoint = 'https://x.openai.azure.com';
        view.ai.openAiDeployment = 'gpt';
      }),
      handlers: { 'ai:testProvider': () => ({ ok: true, message: 'OK', latencyMs: 420 }) },
    });
    renderWithController(<ElectronAiPreview />, h.controller);
    await user.click(screen.getByRole('button', { name: 'Try it' }));
    expect(await screen.findByText('It answered in 420 ms.')).toBeInTheDocument();
    expect(h.inputsOf('ai:testProvider')).toEqual([{ id: 'azure' }]);
    h.stop();
  });
});
