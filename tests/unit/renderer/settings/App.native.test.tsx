import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '@renderer/settings/App';
import { WINDOWS_SWITCH_LABEL } from '@shared/hive/tools/windows/words';
import type { LlmStatus } from '@shared/ipc/areas/llm.contract';
import {
  clearToasts,
  type Handlers,
  renderWithController,
  startController,
  toastTitles,
} from './support';

/** What the Rust app answers to the settings window (native/app/src/bridge.rs and ask.rs). */
const ANSWERED = new Set([
  'ai:clearKey',
  'ai:setKey',
  'ai:test',
  'app:copyText',
  'app:info',
  'app:log',
  'app:openExternal',
  'assistant:clearHistory',
  'assistant:history',
  'capture:start',
  'clipboard:status',
  'doctor:check',
  'doctor:checkUnderWay',
  'doctor:fix',
  'doctor:forgetMemory',
  'doctor:history',
  'doctor:live',
  'doctor:memory',
  'doctor:pendingCheck',
  'doctor:removeHistory',
  'focus:status',
  'guardian:audit',
  'guardian:clearAudit',
  'guardian:setPrivate',
  'guardian:status',
  'guardian:stop',
  'guardian:verifyAudit',
  'hotkeys:set',
  'hotkeys:status',
  'llm:act',
  'llm:cancel',
  'llm:status',
  'llm:use',
  'memory:edit',
  'memory:forget',
  'memory:forgetAll',
  'memory:startFresh',
  'memory:view',
  'notch:agents',
  'notch:screens',
  'notch:status',
  'notch:switchAgent',
  'notch:usage',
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
  'updates:check',
  'updates:install',
  'updates:state',
  'voice:modelCancel',
  'voice:modelEnsure',
  'voice:modelRemove',
  'voice:modelStatus',
  'window:openOnboarding',
  'workflows:view',
]);

const heading = (name: string) => screen.findByRole('heading', { level: 1, name });
const tabNames = () => screen.getAllByRole('tab').map((tab) => tab.textContent);

/** The setup of the smart model before anything is chosen (native/app/src/models.rs). */
const SMART: LlmStatus = {
  chosen: null,
  acts: false,
  confirm: 'ask',
  localOnly: false,
  local: { state: 'missing', receivedBytes: 0, totalBytes: 1_834_000_000 },
  ollama: [],
};

/** The Rust app's answers that the default fake of the pages does not give. */
const RUST: Handlers = {
  'assistant:history': () => ({ entries: [], total: 3 }),
  'doctor:memory': () => ({ state: 'off', problems: [], helped: [] }),
  'guardian:audit': () => ({
    entries: [],
    status: {
      entries: 0,
      files: 0,
      bytes: 0,
      lastSeq: 0,
      lastAt: null,
      healthy: true,
      problem: null,
    },
  }),
  'guardian:status': () => ({ privateSession: false }),
  'llm:status': () => SMART,
  'workflows:view': () => ({
    state: 'ready',
    enabled: false,
    private: false,
    dropped: 0,
    revision: 0,
    workflows: [],
    history: {
      state: 'ready',
      enabled: false,
      dropped: 0,
      total: 0,
      runs: [],
      trouble: [],
      stamp: 'ready|0|0|',
    },
    confirming: false,
    drafting: false,
    puttingBack: false,
    offersPaused: false,
    recording: null,
  }),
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
      'Dashboard',
      'General',
      'Appearance',
      'Notch',
      'Voice',
      'Hotkeys',
      'Circle to Search',
      'Capture Studio',
      'Dictation',
      'Tools',
      'AI',
      'Memory',
      'Workflows',
      'Privacy',
      'Doctor',
      'Guardian',
      'Updates',
      'About',
    ]);
    // By text and within the side bar: by role over the whole of a page like the notch's, each look takes seconds.
    const pageTitled = (title: string) => screen.findByText(title, { selector: 'h1' });
    const nav = within(screen.getByRole('tablist'));
    for (const [page, title] of [
      ['Dashboard', 'Dashboard'],
      ['Appearance', 'Appearance'],
      ['Notch', 'Notch'],
      ['Voice', 'Voice'],
      ['Hotkeys', 'Hotkeys'],
      ['Circle to Search', 'Circle to Search'],
      ['Capture Studio', 'Capture Studio'],
      ['Dictation', 'Dictation'],
      ['Tools', 'Everyday tools'],
      ['AI', 'AI'],
      ['Memory', 'Memory'],
      ['Workflows', 'Workflows'],
      ['Privacy', 'Privacy'],
      ['Doctor', 'PC doctor'],
      ['Guardian', 'Guardian'],
      ['Updates', 'Updates'],
      ['About', 'About'],
    ] as const) {
      await user.click(nav.getByRole('tab', { name: page }));
      await pageTitled(title);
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
    // Every page is opened in turn: far more than the usual time on a busy machine.
  }, 120_000);

  it('sets up the smart answers in one step: the model on this PC, or a key', async () => {
    const user = userEvent.setup();
    const h = await startController({
      section: 'ai',
      handlers: {
        ...RUST,
        'llm:use': (choice) => {
          if (choice.kind === 'openai' && choice.key === 'wrong') {
            throw new Error('That key didn’t work.');
          }
          return {
            ...SMART,
            chosen: choice.kind,
            local: choice.kind === 'local' ? { ...SMART.local, state: 'downloading' } : SMART.local,
          };
        },
        'llm:cancel': () => ({ ...SMART, chosen: 'local' }),
        'llm:act': ({ on, confirm }) => ({
          ...SMART,
          chosen: 'openai',
          acts: on ?? true,
          confirm: confirm ?? 'ask',
        }),
      },
    });
    renderWithController(<App />, h.controller);
    await heading('AI');

    await user.click(await screen.findByRole('radio', { name: 'On this PC' }));
    expect(h.calls).toContainEqual({ channel: 'llm:use', input: { kind: 'local' } });
    h.emit('llm:state', {
      ...SMART,
      chosen: 'local',
      local: { state: 'downloading', receivedBytes: 917_000_000, totalBytes: 1_834_000_000 },
    });
    expect(
      await screen.findByRole('progressbar', { name: 'Downloading the model' }),
    ).toHaveAttribute('aria-valuenow', '50');
    await user.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(await screen.findByRole('button', { name: 'Download' })).toBeInTheDocument();

    await user.click(screen.getByRole('radio', { name: 'My key' }));
    await user.type(screen.getByLabelText('Key'), 'wrong');
    await user.click(screen.getByRole('button', { name: 'Use key' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('That key didn’t work.');
    await user.clear(screen.getByLabelText('Key'));
    await user.type(screen.getByLabelText('Key'), 'sk-good{Enter}');
    expect(await screen.findByText('Using OpenAI.')).toBeInTheDocument();
    expect(screen.getByLabelText('Key')).toHaveValue('');
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();

    // Then it may also do what is asked, asking about each step or only the risky ones.
    await user.click(screen.getByRole('switch', { name: 'Do what you ask' }));
    await user.click(await screen.findByRole('radio', { name: 'Risky steps only' }));
    expect(h.calls.filter((call) => call.channel === 'llm:act').map((call) => call.input)).toEqual([
      { on: true },
      { confirm: 'ask-risky' },
    ]);
    expect(await screen.findByRole('radio', { name: 'Risky steps only' })).toBeChecked();
  });

  it('turns on the tools that it has, and shows no row of the one group that it lacks', async () => {
    const user = userEvent.setup();
    const h = await startController({ section: 'tools', handlers: RUST });
    renderWithController(<App />, h.controller);
    await heading('Everyday tools');
    expect(screen.queryByText('Suggest matches as you type')).not.toBeInTheDocument();
    await user.click(screen.getByRole('switch', { name: 'Look for files and folders' }));
    expect(h.calls).toContainEqual({
      channel: 'settings:update',
      input: { tools: { files: true } },
    });
    await user.click(screen.getByRole('switch', { name: 'Organize files and folders' }));
    expect(h.calls).toContainEqual({
      channel: 'settings:update',
      input: { tools: { fileChanges: true } },
    });
    await user.click(screen.getByRole('switch', { name: WINDOWS_SWITCH_LABEL }));
    expect(h.calls).toContainEqual({
      channel: 'settings:update',
      input: { tools: { windows: true } },
    });
  });

  it('offers none of the rows that it cannot do', async () => {
    const user = userEvent.setup();
    const h = await startController({ section: 'voice', handlers: RUST });
    renderWithController(<App />, h.controller);
    await heading('Voice');
    expect(screen.queryByText('Live conversation')).not.toBeInTheDocument();
    expect(screen.queryByText('Pause wake word on battery saver')).not.toBeInTheDocument();
    const talkOver = screen.getByRole('switch', { name: 'Interrupt by talking' });
    expect(talkOver).not.toBeChecked();
    await user.click(talkOver);
    expect(h.inputsOf('settings:update')).toEqual([{ voice: { bargeIn: true } }]);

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

    await user.click(screen.getByRole('tab', { name: 'Tools' }));
    await heading('Everyday tools');
    expect(screen.queryByText('Suggest matches as you type')).not.toBeInTheDocument();
    expect(screen.queryByText('Also suggest file names')).not.toBeInTheDocument();
    await user.click(screen.getByRole('switch', { name: 'Run saved workflows by voice' }));
    expect(h.inputsOf('settings:update')).toContainEqual({ workflows: { enabled: true } });

    await user.click(screen.getByRole('tab', { name: 'Guardian' }));
    await heading('Guardian');
    expect(screen.getByRole('switch', { name: 'Allow the microphone' })).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole('switch', { name: 'Don’t save what I ask' })).toBeEnabled(),
    );
    expect(screen.queryByText('What agents may look at')).not.toBeInTheDocument();
    expect(screen.queryByText(/Not in this version/)).not.toBeInTheDocument();
    // What the model is held to: the level and the rules for apps.
    await user.click(screen.getByRole('radio', { name: 'Ask for risky steps' }));
    await user.type(screen.getByLabelText('Program'), 'notepad');
    await user.click(screen.getByRole('button', { name: 'Add rule' }));
    await waitFor(() =>
      expect(h.inputsOf('settings:update').slice(-2)).toEqual([
        { guardian: { autonomy: 'ask-risky' } },
        { guardian: { appRules: [expect.objectContaining({ app: 'notepad' })] } },
      ]),
    );
  });
});
