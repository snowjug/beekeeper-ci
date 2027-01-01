import { fireEvent, screen, waitFor, within } from '@testing-library/react';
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
    const user = userEvent.setup();
    const h = await startController({
      view: makeView((view) => {
        view.notch.monitor = 'DELL U2720Q';
        view.notch.alerts = false;
      }),
    });
    renderWithController(<NotchSection />, h.controller);
    const toggle = (name: string) => screen.getByRole('switch', { name });
    const monitor = screen.getByRole('combobox', { name: 'Screen' });

    expect(monitor).toHaveDisplayValue('DELL U2720Q');
    expect(toggle('Songs')).toBeDisabled();

    await user.click(screen.getByRole('radio', { name: 'Notch' }));
    await user.click(screen.getByRole('radio', { name: 'Crystal' }));
    await user.click(screen.getByRole('radio', { name: 'Step aside' }));
    await user.selectOptions(monitor, 'pointer');
    const size = screen.getByRole('slider', { name: 'Pill size' });
    fireEvent.change(size, { target: { value: '120' } });
    fireEvent.pointerUp(size);
    await user.click(toggle('Show in screenshots and screen sharing'));
    await user.selectOptions(screen.getByRole('combobox', { name: 'Processor alarm' }), 'Off');
    await user.click(toggle('Live alerts'));
    expect(toggle('Songs')).toBeEnabled();
    await user.click(toggle('Hide in full screen'));
    expect(toggle('Call it back over videos')).toBeDisabled();
    await user.click(toggle('AI agents'));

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
  }, 20_000);

  it('adds a pick at the end and takes one out, and offers no more once four are chosen', async () => {
    const user = userEvent.setup();
    const h = await startController();
    renderWithController(<NotchSection />, h.controller);
    const picks = within(screen.getByRole('group', { name: 'In the pill and on Home' }));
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

  it('saves the second slider and the AI limits as the Rust app reads them', async () => {
    const user = userEvent.setup();
    const h = await startController();
    renderWithController(<NotchSection />, h.controller);

    await user.click(screen.getByRole('radio', { name: 'Brightness' }));
    await user.click(screen.getByRole('radio', { name: 'Used' }));

    expect(h.inputsOf('settings:update')).toEqual([
      { notch: { brightnessSlider: true } },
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
    const level = (name: string) => screen.getByRole('radio', { name });
    const toggle = (name: string) => screen.getByRole('switch', { name });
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
