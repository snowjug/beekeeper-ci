/** The glass (Rust app on Windows) shows what the bar shows, and its clicks do what the bar's buttons do. */
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ConfirmCard, TimeCard } from '@shared/cards';
import { mirrorToNotch, pressed } from '@renderer/assistant/notch/mirror';
import { notchAnswer, notchView, plainText } from '@renderer/assistant/notch/view';
import { useAssistantStore } from '@renderer/assistant/store';
import { createBridge } from './support';

const store = () => useAssistantStore.getState();

const time: TimeCard = {
  id: 't',
  createdAt: 0,
  kind: 'time',
  iso: '2027-01-01T10:11:00Z',
  timeText: '10:11 AM',
  dateText: 'Friday, January 1, 2027',
  weekday: 'Friday',
  zone: 'Etc/UTC',
  focus: 'time',
  copyText: '10:11 AM',
};

const confirm: ConfirmCard = {
  id: 'c',
  createdAt: 0,
  kind: 'confirm',
  confirmId: 'shut',
  action: 'shutdown',
  title: 'Shut down this PC?',
  confirmLabel: 'Shut down',
  danger: true,
};

const controller = () => ({
  confirm: vi.fn(() => Promise.resolve()),
  cancelConfirm: vi.fn(() => Promise.resolve()),
  cancelTimer: vi.fn(() => Promise.resolve()),
  runAction: vi.fn(() => Promise.resolve()),
  openUrl: vi.fn(() => Promise.resolve()),
  copyCard: vi.fn(() => Promise.resolve()),
  close: vi.fn(() => Promise.resolve()),
});

beforeEach(() => store().reset());

describe('what the glass shows', () => {
  it('is nothing while the bar is not shown', () => {
    store().addCards([time]);
    expect(notchView(store())).toMatchObject({ state: 'idle', answer: null, words: '' });
  });

  it('follows the words while listening and the answer afterwards', () => {
    store().setVisible(true);
    expect(notchView(store()).state).toBe('open');
    store().setListening(true);
    store().setTranscript({ partial: 'what time' });
    expect(notchView(store())).toMatchObject({ state: 'listening', words: 'what time' });
    store().setListening(false);
    store().setTranscript({ partial: '', final: 'what time is it' });
    store().addCards([time]);
    expect(notchView(store())).toMatchObject({
      state: 'idle',
      answer: {
        title: '10:11 AM',
        detail: 'Friday, January 1, 2027',
        buttons: [{ id: 'copy', label: 'Copy' }],
      },
    });
  });

  it('is speaking, not listening, while the microphone that can interrupt the reply has no words', () => {
    store().setVisible(true);
    store().setOrb('speaking');
    store().setListening(true);
    expect(notchView(store()).state).toBe('speaking');
    store().setTranscript({ partial: 'stop' });
    expect(notchView(store())).toMatchObject({ state: 'listening', words: 'stop' });
  });

  it('asks before what cannot be undone, and reads Markdown as words', () => {
    expect(notchAnswer(confirm).buttons).toEqual([
      { id: 'confirm', label: 'Shut down', tone: 'danger' },
      { id: 'deny', label: 'Cancel', tone: 'neutral' },
    ]);
    expect(plainText('# Title\n\n- **bold** and [a link](https://x.y) `code`')).toBe(
      'Title\n\n• bold and a link code',
    );
  });

  it('sends each change once and hears the clicks', async () => {
    const fake = createBridge({ 'notch:voice': () => undefined });
    const done = controller();
    const toggleListening = vi.fn();
    const stop = mirrorToNotch({
      bridge: fake.bridge,
      store: useAssistantStore,
      controller: done,
      toggleListening,
    });
    store().setVisible(true);
    store().setNotice({ text: 'Microphone busy', tone: 'warning' });
    await Promise.resolve();
    store().setTheme('light');
    await Promise.resolve();
    expect(fake.inputsOf('notch:voice')).toEqual([
      expect.objectContaining({ state: 'idle' }),
      expect.objectContaining({
        state: 'open',
        notice: { text: 'Microphone busy', tone: 'warning', button: null },
      }),
    ]);
    store().addCards([confirm]);
    fake.emit('notch:action', { type: 'button', id: 'confirm' });
    fake.emit('notch:action', { type: 'listen' });
    fake.emit('notch:action', { type: 'cancel' });
    expect(done.confirm).toHaveBeenCalledWith('shut');
    expect(toggleListening).toHaveBeenCalledTimes(1);
    expect(done.close).toHaveBeenCalledWith('escape');
    stop();
  });

  it('does what a card’s own buttons do, and nothing for a card that has gone', () => {
    const done = controller();
    const deps = {
      bridge: createBridge({}).bridge,
      store: useAssistantStore,
      controller: done,
      toggleListening: vi.fn(),
    };
    pressed('deny', confirm, deps);
    pressed('copy', time, deps);
    pressed('confirm', undefined, deps);
    pressed('action:7', time, deps);
    expect(done.cancelConfirm).toHaveBeenCalledWith('shut');
    expect(done.copyCard).toHaveBeenCalledWith(time);
    expect(done.confirm).not.toHaveBeenCalled();
    expect(done.runAction).not.toHaveBeenCalled();
  });
});
