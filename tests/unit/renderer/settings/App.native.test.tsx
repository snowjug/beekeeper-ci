import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '@renderer/settings/App';
import {
  clearToasts,
  type Handlers,
  renderWithController,
  startController,
  toastTitles,
} from './support';

/** What the Rust app answers to the settings window (native/app/src/bridge.rs and ask.rs). */
const ANSWERED = new Set([
  'app:copyText',
  'app:info',
  'app:log',
  'app:openExternal',
  'assistant:clearHistory',
  'assistant:history',
  'capture:start',
  'guardian:setPrivate',
  'guardian:status',
  'hotkeys:set',
  'hotkeys:status',
  'memory:edit',
  'memory:forget',
  'memory:forgetAll',
  'memory:startFresh',
  'memory:view',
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

/** The Rust app's answers that the default fake of the pages does not give. */
const RUST: Handlers = {
  'assistant:history': () => ({ entries: [], total: 3 }),
  'guardian:status': () => ({ privateSession: false }),
};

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
    const h = await startController({ handlers: RUST });
    renderWithController(<App />, h.controller);
    await heading('General');
    expect(tabNames()).toEqual([
      'General',
      'Voice',
      'Hotkeys',
      'Circle to Search',
      'Capture Studio',
      'Dictation',
      'Memory',
      'Privacy',
      'Guardian',
      'About',
    ]);
    for (const [page, title] of [
      ['Voice', 'Voice'],
      ['Hotkeys', 'Hotkeys'],
      ['Circle to Search', 'Circle to Search'],
      ['Capture Studio', 'Capture Studio'],
      ['Dictation', 'Dictation'],
      ['Memory', 'Memory'],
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
    // Every page is opened in turn: more than the usual time on a busy machine.
  }, 20_000);

  it('offers none of the rows that it cannot do', async () => {
    const user = userEvent.setup();
    const h = await startController({ section: 'voice', handlers: RUST });
    renderWithController(<App />, h.controller);
    await heading('Voice');
    expect(screen.queryByText('Live conversation')).not.toBeInTheDocument();
    expect(screen.queryByText('Pause wake word on battery saver')).not.toBeInTheDocument();
    expect(screen.queryByText('Interrupt by talking')).not.toBeInTheDocument();

    await user.click(screen.getByRole('tab', { name: 'Hotkeys' }));
    await heading('Hotkeys');
    expect(screen.getByText('Takes a screenshot.')).toBeInTheDocument();
    expect(screen.getByText('Circle anything on screen.')).toBeInTheDocument();

    await user.click(screen.getByRole('tab', { name: 'Privacy' }));
    await heading('Privacy');
    expect(screen.getByRole('button', { name: 'Clear notes' })).toBeInTheDocument();
    expect(screen.getByRole('switch', { name: 'Save conversation history' })).toBeInTheDocument();
    expect(
      await screen.findByText(
        'Deletes 3 saved conversations from this PC, and the old app’s copy.',
      ),
    ).toBeInTheDocument();
    expect(screen.getByText('Also deletes the old app’s copy.')).toBeInTheDocument();
    expect(screen.queryByText('Keep the last conversation after a restart')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Open logs folder' })).toBeNull();

    await user.click(screen.getByRole('tab', { name: 'Memory' }));
    await heading('Memory');
    expect(
      screen.getByRole('switch', { name: 'Remember what I ask Beekeeper to remember' }),
    ).toBeInTheDocument();
    expect(
      screen.queryByText('Use my memories when a task is planned in the cloud'),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole('tab', { name: 'Dictation' }));
    await heading('Dictation');
    expect(screen.queryByText('How the text is entered')).not.toBeInTheDocument();

    await user.click(screen.getByRole('tab', { name: 'Guardian' }));
    await heading('Guardian');
    expect(screen.getByRole('switch', { name: 'Allow the microphone' })).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole('switch', { name: 'Don’t save what I ask' })).toBeEnabled(),
    );
    expect(screen.queryByText('What agents may look at')).not.toBeInTheDocument();
  });
});
