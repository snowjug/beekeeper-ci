/**
 * The setup of the smart answers (the Rust app): a newer state holds over a late answer, a choice that could not be made
 * does not stay ticked, and what the Electron app's settings left on can be changed here.
 */
import { act, cleanup, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SmartSetup } from '@renderer/components/SmartSetup';
import { useSmartSetup, type LlmBridge } from '@renderer/lib/useSmartSetup';
import type { LlmAct, LlmStatus } from '@shared/ipc/areas/llm.contract';

const STATUS: LlmStatus = {
  chosen: null,
  acts: false,
  confirm: 'ask',
  localOnly: false,
  local: { state: 'missing', receivedBytes: 0, totalBytes: 1_834_000_000 },
  ollama: [],
};

afterEach(cleanup);

async function shown(status: Partial<LlmStatus>, replies: Partial<LlmBridge> = {}) {
  let listen: (next: LlmStatus) => void = () => undefined;
  const now = { ...STATUS, ...status };
  const llm: LlmBridge = {
    status: () => Promise.resolve(now),
    use: vi.fn(() => Promise.resolve(now)),
    act: vi.fn(() => Promise.resolve(now)),
    cancel: vi.fn(() => Promise.resolve(now)),
    onState: (listener) => {
      listen = listener;
      return () => undefined;
    },
    ...replies,
  };
  function Page() {
    return <SmartSetup setup={useSmartSetup(llm)} />;
  }
  render(<Page />);
  await act(() => Promise.resolve());
  return { llm, user: userEvent.setup(), emit: (next: LlmStatus) => act(() => listen(next)) };
}

describe('the setup of the smart answers', () => {
  it('keeps a state that came while a choice was answered', async () => {
    let answer: (next: LlmStatus) => void = () => undefined;
    const use = () => new Promise<LlmStatus>((resolve) => (answer = resolve));
    const { user, emit } = await shown({}, { use });
    await user.click(screen.getByRole('radio', { name: /On this PC/ }));
    emit({ ...STATUS, chosen: 'local', local: { ...STATUS.local, state: 'error' } });
    await act(() => {
      answer({ ...STATUS, chosen: 'local', local: { ...STATUS.local, state: 'starting' } });
      return Promise.resolve();
    });
    expect(screen.getByRole('button', { name: 'Retry' })).toBeInTheDocument();
  });

  it('unticks a choice that could not be made, so that it can be tried again', async () => {
    const use = vi.fn(() => Promise.reject(new Error('The settings file is held.')));
    const { user } = await shown({ chosen: 'openai' }, { use });
    await user.click(screen.getByRole('radio', { name: /Off/ }));
    expect(screen.getByRole('alert')).toHaveTextContent('The settings file is held.');
    expect(screen.getByRole('radio', { name: /Off/ })).not.toBeChecked();
    await user.click(screen.getByRole('radio', { name: /Off/ }));
    expect(use).toHaveBeenCalledTimes(2);
  });

  it('leaves "Suggest only" or the allow list only by a press of a button', async () => {
    for (const confirm of ['suggest', 'allow-list'] as const) {
      const { llm, user } = await shown({ chosen: 'local', acts: true, confirm });
      expect(screen.queryByRole('radiogroup', { name: 'Confirm' })).not.toBeInTheDocument();
      expect(llm.act).not.toHaveBeenCalled();
      await user.click(screen.getByRole('button', { name: 'Ask every step' }));
      expect(llm.act).toHaveBeenCalledWith({ confirm: 'ask' });
      cleanup();
    }
  });

  it('switches "Keep questions on this PC" off when asked, and nothing else', async () => {
    const { llm, user } = await shown({ chosen: 'openai', localOnly: true });
    expect(screen.getByText('Your key isn’t used while this is on.')).toBeInTheDocument();
    await user.click(screen.getByRole('switch', { name: 'Keep questions on this PC' }));
    expect(llm.act).toHaveBeenCalledWith({ localOnly: false });
  });

  it('does not turn actions back on with another switch while turning them off is on its way', async () => {
    const act = vi.fn((_change: LlmAct) => new Promise<LlmStatus>(() => undefined));
    const { user } = await shown({ chosen: 'openai', acts: true }, { act });
    await user.click(screen.getByRole('switch', { name: 'Do what you ask' }));
    await user.click(screen.getByRole('switch', { name: 'Keep questions on this PC' }));
    await user.click(screen.getByRole('radio', { name: 'Risky steps only' }));
    expect(act.mock.calls.map(([change]) => change)).toEqual([
      { on: false },
      { localOnly: true },
      { confirm: 'ask-risky' },
    ]);
  });

  it('says why a download is taken up again while it still runs', async () => {
    await shown({
      chosen: 'local',
      local: {
        ...STATUS.local,
        state: 'downloading',
        receivedBytes: 4_900_000,
        message: 'The download stalled. Retrying…',
      },
    });
    expect(screen.getByRole('status')).toHaveTextContent('The download stalled. Retrying…');
  });

  it('follows a choice made in the other window over a card clicked here, which can then be clicked again', async () => {
    const use = vi.fn(() => Promise.resolve({ ...STATUS, chosen: 'off' }));
    const { user, emit } = await shown({ chosen: 'openai' }, { use });
    await user.click(screen.getByRole('radio', { name: /Off/ }));
    emit({ ...STATUS, chosen: 'local' });
    expect(screen.getByRole('radio', { name: /On this PC/ })).toBeChecked();
    await user.click(screen.getByRole('radio', { name: /Off/ }));
    expect(use).toHaveBeenCalledTimes(2);
  });

  it('takes away the Electron app’s monthly limit, which keeps the key from being used', async () => {
    const { llm, user } = await shown({ chosen: 'openai', limit: 5 });
    expect(
      screen.getByText('Your $5 monthly limit can’t be counted here, so cloud models aren’t used.'),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Remove limit' }));
    expect(llm.act).toHaveBeenCalledWith({ removeLimit: true });
  });

  it('takes away the limit of a provider of the Electron app that has no card here', async () => {
    const { llm, user } = await shown({ chosen: 'openrouter', limit: 5 });
    await user.click(screen.getByRole('button', { name: 'Remove limit' }));
    expect(llm.act).toHaveBeenCalledWith({ removeLimit: true });
  });

  it('says where a saved model of Ollama’s cloud sends the questions, and offers to keep them here', async () => {
    await shown({ chosen: 'ollama', ollama: ['llama3.2'], ollamaModel: 'gpt-oss:120b-cloud' });
    expect(
      screen.getByText('That model runs in Ollama’s cloud: your questions go there.'),
    ).toBeInTheDocument();
    expect(screen.getByRole('switch', { name: 'Keep questions on this PC' })).not.toBeChecked();
  });

  it('shows no error for a change that failed after a newer state came', async () => {
    let fail: (why: Error) => void = () => undefined;
    const change = () => new Promise<LlmStatus>((_, reject) => (fail = reject));
    const { user, emit } = await shown({ chosen: 'openai', acts: true }, { act: change });
    await user.click(screen.getByRole('switch', { name: 'Do what you ask' }));
    emit({ ...STATUS, chosen: 'openai', acts: false });
    await act(() => {
      fail(new Error('The settings file is held.'));
      return Promise.resolve();
    });
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('says that Ollama isn’t running rather than "Ready."', async () => {
    await shown({ chosen: 'ollama', ollama: [], ollamaModel: 'qwen3:1.7b' });
    expect(screen.getByText('Ollama isn’t running.')).toBeInTheDocument();
    expect(screen.queryByText('Ready.')).not.toBeInTheDocument();
  });

  it('shows the Ollama model in use, and picks it again when Ollama is chosen', async () => {
    const { llm, user } = await shown({
      chosen: 'off',
      ollama: ['llama3.2', 'qwen3:1.7b'],
      ollamaModel: 'qwen3:1.7b',
    });
    await user.click(screen.getByRole('radio', { name: /Ollama/ }));
    expect(llm.use).toHaveBeenCalledWith({ kind: 'ollama', model: 'qwen3:1.7b' });
    expect(screen.getByLabelText('Model')).toHaveTextContent('qwen3:1.7b');
  });
});
