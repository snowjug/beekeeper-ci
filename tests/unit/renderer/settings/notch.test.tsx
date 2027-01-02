import { act, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from '@renderer/settings/App';
import { SettingsController } from '@renderer/settings/controller';
import { NotchSection } from '@renderer/settings/sections/NotchSection';
import { createSettingsStore } from '@renderer/settings/store';
import type { NotchAgent, NotchAgentTool } from '@shared/ipc/areas/notch.contract';
import {
  clearToasts,
  createFakeBridge,
  gate,
  HOTKEY_STATUS,
  makeInfo,
  makeModel,
  makeSpeech,
  makeView,
  renderWithController,
  startController,
} from './support';

afterEach(() => {
  vi.unstubAllEnvs();
  clearToasts();
});

const heading = (name: string) => screen.findByRole('heading', { level: 1, name });
const notchTab = () => screen.queryByRole('tab', { name: 'Notch' });
// By label: on a page of this size, a query by role takes seconds in jsdom.
const byLabel = (name: string, selector: string) => screen.getByLabelText(name, { selector });
const switchOf = (name: string) => byLabel(name, '[role="switch"]');
const choice = (group: string, name: string) =>
  within(byLabel(group, '[role="radiogroup"]')).getByRole('radio', { name });

describe('the Notch page', () => {
  it.each([
    { app: 'the Rust app on Windows', native: '1', platform: 'win32', shown: true },
    { app: 'the Rust app on Linux', native: '1', platform: 'linux', shown: false },
    { app: 'the Electron app', native: '', platform: 'win32', shown: false },
  ])('is shown in $app: $shown', async ({ native, platform, shown }) => {
    vi.stubEnv('VITE_NATIVE', native);
    const h = await startController({ info: makeInfo({ platform }) });
    renderWithController(<App />, h.controller);
    await heading('General');
    expect(notchTab() !== null).toBe(shown);
    h.emit('settings:navigate', { section: 'notch' });
    expect(h.controller.store.getState().section).toBe(shown ? 'notch' : 'general');
    h.stop();
  });

  it('can be opened before the window knows which system it is on', async () => {
    vi.stubEnv('VITE_NATIVE', '1');
    const info = gate();
    const fake = createFakeBridge({
      'settings:get': () => makeView(),
      'app:info': async () => {
        await info.promise;
        return makeInfo();
      },
      'hotkeys:status': () => HOTKEY_STATUS,
      'voice:modelStatus': () => makeModel(),
      'speech:status': () => makeSpeech(),
      'updates:state': () => ({ status: 'idle' }),
      'app:log': () => undefined,
    });
    const controller = new SettingsController(fake.bridge, createSettingsStore());
    const stop = controller.start();
    renderWithController(<App />, controller);

    fake.emit('settings:navigate', { section: 'notch' });
    expect(await heading('Notch')).toBeInTheDocument();
    expect(notchTab()).toBeNull();

    info.open();
    expect(await screen.findByRole('tab', { name: 'Notch' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
    stop();
  });

  it('saves each change alone, and greys out what another switch turns off', async () => {
    const h = await startController({
      view: makeView((view) => {
        view.notch.monitor = 'DELL U2720Q';
        view.notch.alerts = false;
      }),
    });
    renderWithController(<NotchSection />, h.controller);
    const toggle = switchOf;
    const monitor = byLabel('Screen', 'select');

    expect(monitor).toHaveDisplayValue('DELL U2720Q');
    expect(toggle('Songs')).toBeDisabled();

    // Events sent straight, which is much quicker than a pointer on a page of this size.
    fireEvent.click(choice('Shape', 'Notch'));
    fireEvent.click(choice('Glass', 'Crystal'));
    fireEvent.click(choice('With other windows', 'Step aside'));
    fireEvent.change(monitor, { target: { value: 'pointer' } });
    const size = byLabel('Pill size', 'input');
    fireEvent.change(size, { target: { value: '120' } });
    fireEvent.pointerUp(size);
    fireEvent.click(toggle('Show in screenshots and screen sharing'));
    fireEvent.change(byLabel('Processor alarm', 'select'), { target: { value: '0' } });
    fireEvent.click(toggle('Live alerts'));
    expect(toggle('Songs')).toBeEnabled();
    fireEvent.click(toggle('Hide in full screen'));
    expect(toggle('Call it back over videos')).toBeDisabled();
    fireEvent.click(toggle('AI agents'));

    expect(h.inputsOf('settings:update')).toEqual([
      { notch: { shape: 'bezel' } },
      { notch: { glass: 'crystal' } },
      { notch: { otherWindows: 'stepAside' } },
      { notch: { monitor: 'pointer' } },
      { notch: { pillScale: 120 } },
      { notch: { capturable: true } },
      { notch: { cpuAlarm: 0 } },
      { notch: { alerts: true } },
      { notch: { hideInFullscreen: false } },
      { notch: { agents: true } },
    ]);
    h.stop();
  }, 60_000);

  it('saves each switch of the tabs, bubbles, alerts, agents, games and performance', async () => {
    const h = await startController({
      view: makeView((view) => {
        view.notch.agents = true;
      }),
      handlers: {
        'notch:status': () => ({ keys: {}, battery: true, gpuSensor: null, cpuSensor: null }),
      },
    });
    renderWithController(<NotchSection />, h.controller);
    // Each switch, and the setting it turns: a switch that depends on another comes before that one.
    const clicks: readonly (readonly [string, string, boolean])[] = [
      ['Timer bubble', 'bubbleTimer', false],
      ['Notifications bubble', 'bubbleNotifications', false],
      ['Shelf bubble', 'bubbleShelf', false],
      ['Downloads bubble', 'downloads', false],
      ['Agents bubble', 'bubbleAgents', false],
      ['Finished agents bubble', 'bubbleFinished', false],
      ['Home tab', 'pageHome', false],
      ['Media tab', 'pageMedia', false],
      ['System tab', 'pageSystem', false],
      ['Timer tab', 'pageTimer', false],
      ['Shelf', 'shelf', false],
      ['Clipboard', 'clipboard', false],
      ['AI agents tab', 'pageAgents', false],
      ['Copy text from the screen', 'copyText', false],
      ['Lyrics', 'lyrics', true],
      ['Notification banners', 'notificationBanners', false],
      ['Windows notifications', 'notifications', false],
      ['Songs', 'alertTracks', false],
      ['Devices', 'alertDevices', false],
      ['Finished downloads', 'alertDownloads', false],
      ['Camera and microphone', 'alertPrivacy', false],
      ['Screenshots', 'alertScreenshots', false],
      ['Mute and Caps Lock', 'alertKeys', false],
      ['Welcome back', 'alertGreeting', false],
      ['Show what they ask', 'agentsShowAsks', false],
      ['Light while one waits', 'waitingGlow', false],
      ['T3 Code', 'agentsT3', false],
      ['Antigravity', 'agentsAntigravity', false],
      ['AI limit alert', 'alertAiLimits', false],
      ['Call it back over videos', 'callFromEdge', false],
      ['Game summary', 'playtime', false],
      ['Live glass', 'liveGlass', false],
      ['Animations', 'animations', false],
    ];
    // By label, which is much quicker than by role on a page of this size.
    for (const [name] of clicks) {
      fireEvent.click(switchOf(name));
    }
    const alerts = within(byLabel('Alerts', '[role="group"]'));
    fireEvent.click(await alerts.findByRole('switch', { name: 'Battery' }));
    fireEvent.click(choice('Alert time', 'Long'));
    fireEvent.click(choice('Performance', 'Power saver'));
    fireEvent.change(byLabel('Call it by shortcut', 'select'), { target: { value: 'win' } });

    await waitFor(() =>
      expect(h.inputsOf('settings:update')).toEqual([
        ...clicks.map(([, key, on]) => ({ notch: { [key]: on } })),
        { notch: { alertBattery: true } },
        { notch: { alertDuration: 'long' } },
        { notch: { performance: 'saver' } },
        { notch: { keyFullScreen: 'win' } },
      ]),
    );
    h.stop();
  }, 60_000);

  it('adds a pick at the end and takes one out, and offers no more once four are chosen', async () => {
    const user = userEvent.setup();
    const h = await startController();
    renderWithController(<NotchSection />, h.controller);
    const picks = within(byLabel('In the pill and on Home', '[role="group"]'));
    const pick = (name: string) => picks.getByRole('switch', { name });

    await user.click(pick('RAM'));
    expect(pick('Battery')).toBeDisabled();
    await user.click(pick('GPU temperature'));
    expect(pick('Battery')).toBeEnabled();
    await user.click(pick('Battery'));

    expect(h.inputsOf('settings:update')).toEqual([
      { notch: { picks: ['gpu', 'cpu', 'weather', 'ram'] } },
      { notch: { picks: ['cpu', 'weather', 'ram'] } },
      { notch: { picks: ['cpu', 'weather', 'ram', 'battery'] } },
    ]);
    h.stop();
  });

  it('saves the second slider, the song in the pill and the AI limits as the Rust app reads them', async () => {
    const user = userEvent.setup();
    const h = await startController();
    renderWithController(<NotchSection />, h.controller);

    await user.click(choice('Second slider', 'Brightness'));
    await user.click(switchOf('Song in the pill'));
    await user.click(choice('AI limits', 'Used'));

    expect(h.inputsOf('settings:update')).toEqual([
      { notch: { brightnessSlider: true } },
      { notch: { musicInPill: false } },
      { notch: { aiLeft: false } },
    ]);
    h.stop();
  });

  it('shows as much as the level says, and brings back the choices that were custom', async () => {
    const user = userEvent.setup();
    const h = await startController({
      view: makeView((view) => {
        view.notch.alertTracks = false;
      }),
    });
    renderWithController(<NotchSection />, h.controller);
    const level = (name: string) => choice('How much to show', name);
    const toggle = switchOf;
    expect(level('Custom')).toBeChecked();
    await user.click(level('Custom'));
    expect(toggle('Songs')).not.toBeChecked();
    expect(h.inputsOf('settings:update')).toEqual([]);

    await user.click(level('Essential'));
    await waitFor(() => expect(toggle('System tab')).not.toBeChecked());
    expect(level('Essential')).toBeChecked();
    expect(toggle('Notifications bubble')).toBeChecked();
    expect(toggle('Copy text from the screen')).not.toBeChecked();

    await user.click(level('Custom'));
    await waitFor(() => expect(toggle('System tab')).toBeChecked());
    expect(toggle('Songs')).not.toBeChecked();

    await user.click(level('Everything'));
    await waitFor(() => expect(toggle('Songs')).toBeChecked());
    h.stop();
  });

  it('says how it opens, sets the units and the weather city, and shows the alarms in °F', async () => {
    const user = userEvent.setup();
    const h = await startController();
    renderWithController(<NotchSection />, h.controller);

    await user.click(choice('How it opens', 'Click only'));
    await user.click(switchOf('12-hour clock'));
    await user.click(choice('Temperatures', '°F'));
    expect(byLabel('Graphics card alarm', 'select')).toHaveDisplayValue('185 °F');
    const city = byLabel('Weather city', 'input');
    await user.type(city, 'Tokyo{Enter}');
    await waitFor(() =>
      expect(h.main.view.general.weatherLocation).toEqual({ mode: 'manual', city: 'Tokyo' }),
    );
    await user.clear(city);
    await user.keyboard('{Enter}');
    await waitFor(() =>
      expect(h.main.view.general.weatherLocation).toEqual({ mode: 'auto', city: '' }),
    );
    expect(h.inputsOf('settings:update').slice(0, 3)).toEqual([
      { notch: { openOnClick: true } },
      { notch: { hour12: true } },
      { general: { units: 'imperial' } },
    ]);
    h.stop();
  }, 30_000);

  it('warns about a shortcut that another program or Beekeeper has, and asks again after a change', async () => {
    const user = userEvent.setup();
    let keys: Record<string, 'taken' | 'beekeeper'> = {
      keyPanel: 'taken',
      keyNotifications: 'beekeeper',
      keyMicrophone: 'taken',
    };
    const h = await startController({
      view: makeView((view) => {
        view.notch.keyPanel = 'ctrl';
        view.notch.keyNotifications = 'ctrl';
        view.notch.copyText = false;
      }),
      handlers: {
        'notch:status': () => ({ keys, battery: null, gpuSensor: null, cpuSensor: null }),
      },
    });
    renderWithController(<NotchSection />, h.controller);
    const key = (name: string) => byLabel(name, 'select');

    expect(
      await screen.findByText('Already used by another program: choose another.'),
    ).toBeInTheDocument();
    expect(
      screen.getByText('Beekeeper’s own shortcut uses it: choose another.'),
    ).toBeInTheDocument();
    // The microphone's is off, so nothing is said of it; Copy text is off, so its key is greyed out.
    expect(screen.getAllByText(/choose another/)).toHaveLength(2);
    expect(key('Copy text')).toBeDisabled();

    keys = {};
    await user.selectOptions(key('Open the panel'), 'Win+Alt+N');
    await waitFor(() => expect(screen.queryByText(/choose another/)).toBeNull());
    expect(h.inputsOf('notch:status')).toHaveLength(2);
    expect(h.inputsOf('settings:update')).toEqual([{ notch: { keyPanel: 'win' } }]);
    h.stop();
  });

  it.each([
    { pc: 'a PC without a battery', battery: false, shown: false },
    { pc: 'a laptop', battery: true, shown: true },
  ])('offers the battery’s alert and "Automatic" on $pc: $shown', async ({ battery, shown }) => {
    const h = await startController({
      handlers: {
        'notch:status': () => ({ keys: {}, battery, gpuSensor: false, cpuSensor: false }),
      },
    });
    renderWithController(<NotchSection />, h.controller);
    expect(await screen.findByText(/no graphics card temperature/)).toBeInTheDocument();
    expect(screen.getByText(/Needs MSI Afterburner running/)).toBeInTheDocument();

    const alerts = within(byLabel('Alerts', '[role="group"]'));
    expect(alerts.queryByRole('switch', { name: 'Battery' }) !== null).toBe(shown);
    const modes = within(byLabel('Performance', '[role="radiogroup"]'));
    expect(modes.queryByRole('radio', { name: 'Automatic' }) !== null).toBe(shown);
    // Without a battery, "Automatic" is Smooth.
    expect(modes.getByRole('radio', { name: shown ? 'Automatic' : 'Smooth' })).toBeChecked();
    h.stop();
  });

  it('shows what Beekeeper uses now, again every 2 s while it is shown', async () => {
    let asked = 0;
    const h = await startController({
      handlers: {
        'notch:usage': () => {
          asked += 1;
          return asked === 1 ? { cpu: null, mb: 212.4 } : { cpu: 3.46, mb: 230 };
        },
      },
    });
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    try {
      const page = renderWithController(<NotchSection />, h.controller);
      expect(await screen.findByText('212 MB')).toBeInTheDocument();
      await act(() => vi.advanceTimersByTimeAsync(2000));
      expect(await screen.findByText('3.5%')).toBeInTheDocument();
      expect(screen.getByText('230 MB')).toBeInTheDocument();
      page.unmount();
      await act(() => vi.advanceTimersByTimeAsync(4000));
      expect(asked).toBe(2);
    } finally {
      vi.useRealTimers();
    }
    h.stop();
  });

  it('resets the notch only on a second press within 3.5 s', async () => {
    const h = await startController({
      view: makeView((view) => {
        view.notch.shape = 'bezel';
        view.notch.picks = ['ram'];
        view.notch.keyPanel = 'win';
      }),
    });
    renderWithController(<NotchSection />, h.controller);
    const button = (words: string) =>
      screen.getByText(words, { selector: 'button, button *' }).closest('button') as HTMLElement;

    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    try {
      fireEvent.click(button('Reset'));
      expect(button('Sure?')).toBeInTheDocument();
      act(() => {
        vi.advanceTimersByTime(3500);
      });
      expect(screen.queryByText('Sure?', { selector: 'button, button *' })).toBeNull();
    } finally {
      vi.useRealTimers();
    }
    expect(h.inputsOf('settings:update')).toEqual([]);

    fireEvent.click(button('Reset'));
    fireEvent.click(button('Sure?'));
    await waitFor(() =>
      expect(h.inputsOf('settings:update')).toEqual([
        { notch: { shape: 'pill', picks: ['gpu', 'cpu', 'weather'], keyPanel: 'off' } },
      ]),
    );
    h.stop();
  });

  it('finds rows by every word whatever the accents, and Esc clears the search, then closes', async () => {
    const user = userEvent.setup();
    const h = await startController({ handlers: { 'window:closeSelf': () => undefined } });
    renderWithController(<NotchSection />, h.controller);
    const search = byLabel('Search the notch’s settings', 'input');
    const switched = (name: string) =>
      screen.queryByLabelText(name, { selector: '[role="switch"]' });

    // Just typing searches.
    await user.keyboard('cámera mícro');
    expect(search).toHaveFocus();
    expect(switched('Songs')).toBeNull();
    // What is found is the row itself, and works.
    await user.click(switchOf('Camera and microphone'));
    expect(h.inputsOf('settings:update')).toEqual([{ notch: { alertPrivacy: false } }]);

    await user.clear(search);
    await user.type(search, 'camera timer');
    expect(screen.getByText('No settings found.')).toBeInTheDocument();
    await user.keyboard('{Escape}');
    expect(search).toHaveValue('');
    expect(switched('Songs')).not.toBeNull();
    expect(h.inputsOf('window:closeSelf')).toEqual([]);

    // By a group's title, and by what a row of its own kind holds.
    await user.keyboard('{Control>}f{/Control}vram');
    expect(search).toHaveValue('vram');
    expect(byLabel('In the pill and on Home', '[role="group"]')).toBeInTheDocument();
    expect(screen.queryByLabelText('Shape', { selector: '[role="radiogroup"]' })).toBeNull();
    await user.keyboard('{Escape}{Escape}');
    await waitFor(() => expect(h.inputsOf('window:closeSelf')).toHaveLength(1));
    h.stop();
  }, 30_000);

  it('is worked with the keyboard: Tab, arrows and Space', async () => {
    const user = userEvent.setup();
    const h = await startController();
    renderWithController(<NotchSection />, h.controller);

    await user.tab();
    expect(byLabel('Search the notch’s settings', 'input')).toHaveFocus();
    await user.tab();
    expect(switchOf('Use the notch')).toHaveFocus();
    await user.keyboard(' ');
    await user.tab();
    expect(choice('How much to show', 'Everything')).toHaveFocus();
    await user.keyboard('{ArrowLeft}');
    expect(choice('How much to show', 'Essential')).toHaveFocus();
    await user.tab();
    expect(choice('How it opens', 'Hover')).toHaveFocus();
    await user.keyboard('{ArrowRight}');
    expect(choice('How it opens', 'Click only')).toBeChecked();

    const sent = h.inputsOf('settings:update');
    expect(sent[0]).toEqual({ notch: { enabled: false } });
    expect(sent[1]).toMatchObject({ notch: { pageSystem: false } });
    expect(sent[2]).toEqual({ notch: { openOnClick: true } });
    h.stop();
  }, 30_000);

  it('draws the closed pill with what was picked, in °F with imperial units', async () => {
    const h = await startController({
      view: makeView((view) => {
        view.general.units = 'imperial';
        view.notch.picks = ['gpu', 'gpu-load', 'network'];
      }),
    });
    renderWithController(<NotchSection />, h.controller);
    expect(screen.getByRole('img', { name: /^The closed pill: / })).toHaveAccessibleName(
      /^The closed pill: \d\d:\d\d, GPU 126° 34%, ↓48 ↑6$/,
    );
    h.stop();
  });

  it('unpins the agent in the pill, and lets Claude Code be answered from the notch or not', async () => {
    const user = userEvent.setup();
    const claude: NotchAgent = {
      tool: 'claude',
      name: 'Claude Code',
      status: 'on',
      answers: true,
      canAnswer: true,
    };
    const h = await startController({
      view: makeView((view) => {
        view.notch.agents = true;
        view.notch.aiAgent = 'Claude';
      }),
      handlers: {
        'notch:agents': () => ({ agents: [claude] }),
        'notch:switchAgent': ({ answers }) => ({ ok: true, agents: [{ ...claude, answers }] }),
      },
    });
    renderWithController(<NotchSection />, h.controller);

    expect(screen.getByText('Pinned: Claude.')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Automatic' }));
    expect(screen.queryByText('Pinned: Claude.')).toBeNull();
    const answer = await screen.findByRole('switch', { name: 'Answer Claude Code from the notch' });
    await user.click(answer);
    await waitFor(() => expect(answer).not.toBeChecked());
    expect(h.inputsOf('settings:update')).toEqual([{ notch: { aiAgent: '' } }]);
    expect(h.inputsOf('notch:switchAgent')).toEqual([{ tool: 'claude', on: true, answers: false }]);
    h.stop();
  });

  it('offers this PC’s screens and saves the one picked by its id', async () => {
    const user = userEvent.setup();
    const h = await startController({
      view: makeView((view) => {
        view.notch.monitor = 'DELL U2720Q';
      }),
      handlers: {
        'notch:screens': () => ({
          screens: [
            { id: 'BOE0812', name: 'Laptop screen' },
            { id: 'DEL41D9', name: 'DELL U2720Q' },
          ],
        }),
      },
    });
    renderWithController(<NotchSection />, h.controller);
    const screens = screen.getByRole('combobox', { name: 'Screen' });
    await waitFor(() => expect(screens).toHaveTextContent('Laptop screen'));
    // Saved by its name, it stays chosen.
    expect(screens).toHaveDisplayValue('DELL U2720Q');
    await user.selectOptions(screens, 'Laptop screen');
    expect(h.inputsOf('settings:update')).toEqual([{ notch: { monitor: 'BOE0812' } }]);
    h.stop();
  });

  it('lists the agents only while AI agents are on, and connects and disconnects each', async () => {
    const user = userEvent.setup();
    const agent = (tool: NotchAgentTool, name: string): NotchAgent => ({
      tool,
      name,
      status: tool === 'gemini' ? 'missing' : 'off',
      answers: false,
      canAnswer: tool !== 'gemini',
    });
    let agents = [
      agent('claude', 'Claude Code'),
      agent('codex', 'Codex'),
      agent('gemini', 'Gemini CLI'),
    ];
    const h = await startController({
      handlers: {
        'notch:agents': () => ({ agents }),
        'notch:switchAgent': ({ tool, on, answers }) => {
          if (tool === 'claude') return { ok: false, message: 'Not connected.', agents };
          agents = agents.map((each) =>
            each.tool === tool ? { ...each, status: on ? 'on' : 'off', answers } : each,
          );
          return { ok: true, agents };
        },
      },
    });
    renderWithController(<NotchSection />, h.controller);
    const toggle = (name: string) => screen.getByRole('switch', { name });
    expect(h.inputsOf('notch:agents')).toEqual([]);

    await user.click(toggle('AI agents'));
    expect(await screen.findByRole('switch', { name: 'Codex' })).not.toBeChecked();
    expect(toggle('Gemini CLI')).toBeDisabled();
    expect(toggle('Answer from the notch')).toBeDisabled();

    await user.click(toggle('Claude Code'));
    expect(await screen.findByText('Not connected.')).toBeInTheDocument();
    expect(toggle('Claude Code')).not.toBeChecked();

    await user.click(toggle('Codex'));
    await waitFor(() => expect(toggle('Answer from the notch')).toBeEnabled());
    await user.click(toggle('Answer from the notch'));
    await waitFor(() => expect(toggle('Answer from the notch')).toBeChecked());
    await user.click(toggle('Codex'));
    await waitFor(() => expect(toggle('Codex')).not.toBeChecked());
    expect(screen.queryByText('Not connected.')).toBeNull();

    expect(h.inputsOf('notch:switchAgent')).toEqual([
      { tool: 'claude', on: true, answers: true },
      { tool: 'codex', on: true, answers: false },
      { tool: 'codex', on: true, answers: true },
      { tool: 'codex', on: false, answers: false },
    ]);

    await user.click(toggle('AI agents'));
    expect(screen.queryByRole('switch', { name: 'Codex' })).toBeNull();
    expect(h.inputsOf('notch:agents')).toHaveLength(1);
    h.stop();
  });
});
