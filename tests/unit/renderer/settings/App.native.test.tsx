import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '@renderer/settings/App';
import { clearToasts, renderWithController, startController, toastTitles } from './support';

/** What the Rust app answers to the settings window (native/app/src/bridge.rs and ask.rs). */
const ANSWERED = new Set([
  'app:copyText',
  'app:info',
  'app:log',
  'app:openExternal',
  'capture:start',
  'hotkeys:set',
  'hotkeys:status',
  'os:openMicSettings',
  'privacy:clearNotes',
  'settings:get',
  'settings:update',
  'speech:cancelPack',
  'speech:ensurePack',
  'speech:preload',
  'speech:removePack',
  'speech:status',
  'speech:synthesize',
  'voice:modelCancel',
  'voice:modelEnsure',
  'voice:modelRemove',
  'voice:modelStatus',
  'window:openOnboarding',
]);

const heading = (name: string) => screen.findByRole('heading', { level: 1, name });
const tabNames = () => screen.getAllByRole('tab').map((tab) => tab.textContent);

describe('the settings window of the Rust app', () => {
  beforeEach(() => {
    vi.stubEnv('VITE_NATIVE', '1');
  });
  afterEach(() => {
    vi.unstubAllEnvs();
    clearToasts();
  });

  it('has the pages of what it does, and asks only what it answers on each of them', async () => {
    const user = userEvent.setup();
    const h = await startController();
    renderWithController(<App />, h.controller);
    await heading('General');
    expect(tabNames()).toEqual([
      'General',
      'Voice',
      'Hotkeys',
      'Capture Studio',
      'Dictation',
      'Privacy',
      'Guardian',
      'About',
    ]);
    for (const [page, title] of [
      ['Voice', 'Voice'],
      ['Hotkeys', 'Hotkeys'],
      ['Capture Studio', 'Capture Studio'],
      ['Dictation', 'Dictation'],
      ['Privacy', 'Privacy'],
      ['Guardian', 'Guardian'],
      ['About', 'About'],
    ] as const) {
      await user.click(screen.getByRole('tab', { name: page }));
      await heading(title);
    }
    expect([...new Set(h.calls.map((call) => call.channel))].sort()).toEqual(
      expect.arrayContaining(['app:info', 'hotkeys:status', 'settings:get']),
    );
    expect(h.calls.map((call) => call.channel).filter((name) => !ANSWERED.has(name))).toEqual([]);
    expect(toastTitles()).toEqual([]);

    h.emit('settings:navigate', { section: 'hive' });
    expect(await heading('About')).toBeInTheDocument();
    h.emit('settings:navigate', { section: 'voice' });
    expect(await heading('Voice')).toBeInTheDocument();
  });

  it('offers none of the rows that it cannot do', async () => {
    const user = userEvent.setup();
    const h = await startController({ section: 'voice' });
    renderWithController(<App />, h.controller);
    await heading('Voice');
    expect(screen.queryByText('Live conversation')).not.toBeInTheDocument();
    expect(screen.queryByText('Pause wake word on battery saver')).not.toBeInTheDocument();
    expect(screen.queryByText('Interrupt by talking')).not.toBeInTheDocument();

    await user.click(screen.getByRole('tab', { name: 'Hotkeys' }));
    await heading('Hotkeys');
    expect(screen.getByText('Takes a screenshot.')).toBeInTheDocument();
    expect(screen.queryByText('Circle anything on screen.')).not.toBeInTheDocument();

    await user.click(screen.getByRole('tab', { name: 'Privacy' }));
    await heading('Privacy');
    expect(screen.getByRole('button', { name: 'Clear notes' })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(/Clear history/)).not.toBeInTheDocument());

    await user.click(screen.getByRole('tab', { name: 'Guardian' }));
    await heading('Guardian');
    expect(screen.getByRole('switch', { name: 'Allow the microphone' })).toBeInTheDocument();
    expect(screen.queryByText('What agents may look at')).not.toBeInTheDocument();
  });
});
