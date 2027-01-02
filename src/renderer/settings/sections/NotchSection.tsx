import { useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { Button } from '@renderer/components/Button';
import {
  Segmented,
  SelectField,
  SettingRow,
  ToggleRow,
  type SegmentedOption,
  type SelectOption,
} from '@renderer/components/forms';
import { NOTCH_ALARM, NOTCH_SCALE, NotchSchema, type NotchSettings } from '@shared/notch/settings';
import { useSectionUpdater, useSetter, useView } from '../context';
import { validateCity } from '../lib/validation';
import { ConfirmButton } from '../ui/ConfirmButton';
import { SliderField, TextField } from '../ui/fields';
import { SectionPage } from '../ui/SectionPage';
import { AgentRows } from './notch/AgentRows';
import { UsageRows, useNotchStatus } from './notch/live';
import { PICK_WORDS, PickRows } from './notch/PickRows';
import { PillPreview } from './notch/PillPreview';
import { ScreenRow } from './notch/ScreenRow';
import { Group, Search, SearchBox } from './notch/search';
import { ShortcutRow, type Shortcut } from './notch/ShortcutRow';

/** The settings of the notch that are a switch. */
type Switch = {
  [K in keyof NotchSettings]: NotchSettings[K] extends boolean ? K : never;
}[keyof NotchSettings];

interface SwitchRow {
  key: Switch;
  label: string;
  description: string;
  /** The switch that this one depends on: greyed out while that one is off. */
  under?: Switch;
}

const SHAPES: readonly SegmentedOption<NotchSettings['shape']>[] = [
  { value: 'pill', label: 'Pill' },
  { value: 'bezel', label: 'Notch' },
];

const GLASS: readonly SegmentedOption<NotchSettings['glass']>[] = [
  { value: 'smoked', label: 'Smoked' },
  { value: 'crystal', label: 'Crystal' },
];

const OTHER_WINDOWS: readonly SegmentedOption<NotchSettings['otherWindows']>[] = [
  { value: 'visible', label: 'Visible' },
  { value: 'stepAside', label: 'Step aside' },
  { value: 'desktopOnly', label: 'Desktop only' },
];

const OPENS: readonly SegmentedOption<'hover' | 'click'>[] = [
  { value: 'hover', label: 'Hover' },
  { value: 'click', label: 'Click only' },
];

const UNITS: readonly SegmentedOption<'metric' | 'imperial'>[] = [
  { value: 'metric', label: '°C' },
  { value: 'imperial', label: '°F' },
];

const SECOND_SLIDERS: readonly SegmentedOption<'mic' | 'brightness'>[] = [
  { value: 'mic', label: 'Microphone' },
  { value: 'brightness', label: 'Brightness' },
];

const AI_LIMITS: readonly SegmentedOption<'left' | 'used'>[] = [
  { value: 'left', label: 'Left' },
  { value: 'used', label: 'Used' },
];

const FULL_SCREEN: SwitchRow = {
  key: 'hideInFullscreen',
  label: 'Hide in full screen',
  description: 'Stays out of the way of games and videos.',
};

const FROM_THE_TOP: SwitchRow = {
  key: 'callFromEdge',
  label: 'Call it back over videos',
  description: 'Push the pointer to the top centre. Never over a game.',
  under: 'hideInFullscreen',
};

const TOASTS: readonly SwitchRow[] = [
  {
    key: 'notifications',
    label: 'Windows notifications',
    description: 'They drop down from the notch.',
  },
  {
    key: 'notificationBanners',
    label: 'Notification banners',
    description: 'Off: they only wait in the list.',
    under: 'notifications',
  },
];

const PAGES: readonly SwitchRow[] = [
  { key: 'pageHome', label: 'Home tab', description: 'What you picked for the pill, in large.' },
  { key: 'pageMedia', label: 'Media tab', description: 'What is playing, and its controls.' },
  { key: 'pageSystem', label: 'System tab', description: 'Use, temperatures and programs.' },
  { key: 'pageTimer', label: 'Timer tab', description: 'A countdown.' },
  { key: 'shelf', label: 'Shelf', description: 'Files you drag onto it wait there.' },
  {
    key: 'clipboard',
    label: 'Clipboard',
    description: 'The last things you copied, kept in memory only.',
  },
  {
    key: 'pageAgents',
    label: 'AI agents tab',
    description: 'Chats at work or waiting for you.',
    under: 'agents',
  },
];

const PANEL: readonly SwitchRow[] = [
  {
    key: 'copyText',
    label: 'Copy text from the screen',
    description: 'Its button on the notch, and its shortcut.',
  },
  {
    key: 'lyrics',
    label: 'Lyrics',
    description: 'Looked up on lrclib.net by title and artist. Never in a private session.',
  },
];

const BUBBLES: readonly SwitchRow[] = [
  { key: 'bubbleTimer', label: 'Timer bubble', description: 'The time left while it runs.' },
  {
    key: 'bubbleNotifications',
    label: 'Notifications bubble',
    description: 'Who wrote, until you open them.',
    under: 'notifications',
  },
  {
    key: 'bubbleShelf',
    label: 'Shelf bubble',
    description: 'How many files wait there.',
    under: 'shelf',
  },
  { key: 'downloads', label: 'Downloads bubble', description: 'While files come down.' },
  {
    key: 'bubbleAgents',
    label: 'Agents bubble',
    description: 'While one works or waits.',
    under: 'agents',
  },
  {
    key: 'bubbleFinished',
    label: 'Finished agents bubble',
    description: 'A dot until you open its chat.',
    under: 'agents',
  },
];

const ALERTS: readonly SwitchRow[] = [
  { key: 'alerts', label: 'Live alerts', description: 'Small alerts when something happens.' },
  { key: 'alertTracks', label: 'Songs', description: 'When the song changes.', under: 'alerts' },
  {
    key: 'alertDevices',
    label: 'Devices',
    description: 'When one is plugged in or out.',
    under: 'alerts',
  },
  {
    key: 'alertDownloads',
    label: 'Finished downloads',
    description: 'When a file is ready.',
    under: 'alerts',
  },
  {
    key: 'alertPrivacy',
    label: 'Camera and microphone',
    description: 'When an app uses them.',
    under: 'alerts',
  },
  {
    key: 'alertScreenshots',
    label: 'Screenshots',
    description: 'When you take one.',
    under: 'alerts',
  },
  {
    key: 'alertKeys',
    label: 'Mute and Caps Lock',
    description: 'When the microphone is muted or Caps Lock switched.',
    under: 'alerts',
  },
  {
    key: 'alertGreeting',
    label: 'Welcome back',
    description: 'When you unlock the PC.',
    under: 'alerts',
  },
];

/** Offered where there is a battery to speak of. */
const BATTERY: SwitchRow = {
  key: 'alertBattery',
  label: 'Battery',
  description: 'Charger plugged in or out, and a low battery.',
};

const DURATIONS: readonly SegmentedOption<NotchSettings['alertDuration']>[] = [
  { value: 'short', label: 'Short' },
  { value: 'normal', label: 'Normal' },
  { value: 'long', label: 'Long' },
];

const PERFORMANCE: readonly SegmentedOption<NotchSettings['performance']>[] = [
  { value: 'auto', label: 'Automatic' },
  { value: 'smooth', label: 'Smooth' },
  { value: 'saver', label: 'Power saver' },
];

const AGENT_SWITCHES: readonly SwitchRow[] = [
  {
    key: 'agentsShowAsks',
    label: 'Show what they ask',
    description: 'A card to answer from. Off: each asks in its own window.',
  },
  {
    key: 'waitingGlow',
    label: 'Light while one waits',
    description: 'The edge stays lit until you answer.',
  },
  { key: 'agentsT3', label: 'T3 Code', description: 'Its conversations get bubbles too.' },
  {
    key: 'agentsAntigravity',
    label: 'Antigravity',
    description: 'Seen by its window title; nothing of it is changed.',
  },
];

/** What the search finds the rows of the agents by. */
const AGENT_WORDS =
  'Claude Code Codex Gemini CLI Copilot CLI OpenCode Kilo Code Qwen Code connect hook answer from the notch';

/** The combinations that the Rust app registers for each (`notch::keys`). */
const SHORTCUTS: readonly Shortcut[] = [
  {
    setting: 'keyPanel',
    label: 'Open the panel',
    description: 'Opens and closes it, from any program.',
    ctrl: 'Ctrl+Alt+N',
    win: 'Win+Alt+N',
  },
  {
    setting: 'keyNotifications',
    label: 'Notifications',
    description: 'Opens and closes their list, from any program.',
    ctrl: 'Ctrl+Alt+M',
    win: 'Win+Alt+J',
    under: 'notifications',
  },
  {
    setting: 'keyCopyText',
    label: 'Copy text',
    description: 'Copies the text from an area of the screen.',
    ctrl: 'Ctrl+Alt+T',
    win: 'Win+Alt+C',
    under: 'copyText',
  },
  {
    setting: 'keyMicrophone',
    label: 'Mute the microphone',
    description: 'Mutes and unmutes it, in games too.',
    ctrl: 'Ctrl+Alt+V',
    win: 'Win+Alt+V',
  },
  {
    setting: 'keyAgents',
    label: 'Waiting agent',
    description: 'Goes to the agent that waits for you, then the next.',
    ctrl: 'Ctrl+Alt+A',
    win: 'Win+Alt+A',
    under: 'agents',
  },
];

const CALL_KEY: Shortcut = {
  setting: 'keyFullScreen',
  label: 'Call it by shortcut',
  description: 'Over a game or video. Held only while one fills the screen.',
  ctrl: 'Ctrl+Alt+N',
  win: 'Win+Alt+N',
  under: 'hideInFullscreen',
};

/** Off, and LiquidNotch's temperatures. */
const ALARM_DEGREES: readonly number[] = [
  0,
  ...Array.from(
    { length: (NOTCH_ALARM.max - NOTCH_ALARM.min) / 5 + 1 },
    (_, step) => NOTCH_ALARM.min + step * 5,
  ),
];

/** The fixed temperatures, plus the saved one when it is not one of them (so it is never shown wrong). */
function alarmOptions(current: number, imperial: boolean): SelectOption[] {
  const degrees = ALARM_DEGREES.includes(current)
    ? ALARM_DEGREES
    : [...ALARM_DEGREES, current].sort((a, b) => a - b);
  const said = (value: number): string =>
    imperial ? `${Math.round((value * 9) / 5 + 32)} °F` : `${value} °C`;
  return degrees.map((value) => ({
    value: String(value),
    label: value === 0 ? 'Off' : said(value),
  }));
}

function percent(value: number): string {
  return `${value}%`;
}

/** A row of its own kind, by the words that the search finds it by. */
function Found({ children }: { find: string; children: ReactNode }) {
  return <>{children}</>;
}

/** The switches that "How much to show" sets, as LiquidNotch's levels do: its tabs, bubbles and alerts, not its looks,
 * the agents or the battery. */
const SHOWN = [
  'pageHome',
  'pageMedia',
  'pageSystem',
  'pageTimer',
  'shelf',
  'clipboard',
  'bubbleTimer',
  'bubbleNotifications',
  'bubbleShelf',
  'downloads',
  'bubbleFinished',
  'alerts',
  'alertTracks',
  'alertDevices',
  'alertDownloads',
  'alertPrivacy',
  'alertScreenshots',
  'alertKeys',
  'alertGreeting',
  'playtime',
  'copyText',
] as const satisfies readonly Switch[];

/** What "Essential" leaves off. */
const NOT_ESSENTIAL: readonly string[] = [
  'pageSystem',
  'pageTimer',
  'shelf',
  'clipboard',
  'bubbleShelf',
  'alertTracks',
  'alertDownloads',
  'alertScreenshots',
  'alertKeys',
  'alertGreeting',
  'playtime',
  'copyText',
];

type Level = 'essential' | 'everything' | 'custom';

const LEVELS: readonly SegmentedOption<Level>[] = [
  { value: 'essential', label: 'Essential' },
  { value: 'everything', label: 'Everything' },
  { value: 'custom', label: 'Custom' },
];

const LEVEL_TEXT: Record<Level, string> = {
  essential: 'Home, media, notifications and little else.',
  everything: 'Every tab, bubble and alert.',
  custom: 'As you chose them, switch by switch.',
};

const switchedOff = (notch: NotchSettings) => SHOWN.filter((key) => !notch[key]);

function levelOf(notch: NotchSettings): Level {
  const off = switchedOff(notch);
  if (off.length === 0) return 'everything';
  const essential =
    off.length === NOT_ESSENTIAL.length && off.every((key) => NOT_ESSENTIAL.includes(key));
  return essential ? 'essential' : 'custom';
}

/** The switches of `level`; leaving "Custom" keeps its own choices in `customShow`. */
function atLevel(notch: NotchSettings, level: Level): Partial<NotchSettings> {
  const custom = notch.customShow.split(',');
  const off: readonly string[] = { essential: NOT_ESSENTIAL, everything: [], custom }[level];
  const switches: Partial<Record<Switch, boolean>> = Object.fromEntries(
    SHOWN.map((key) => [key, !off.includes(key)]),
  );
  if (levelOf(notch) !== 'custom') return switches;
  return { ...switches, customShow: switchedOff(notch).join(',') };
}

/** The notch of the Rust app on Windows, which stands for the bar. */
export function NotchSection() {
  const { notch, general } = useView();
  const setNotch = useSetter('notch');
  const setGeneral = useSetter('general');
  const setSeveral = useSectionUpdater('notch');
  const status = useNotchStatus(notch);
  const [query, setQuery] = useState('');
  const [nothing, setNothing] = useState(false);
  const list = useRef<HTMLDivElement>(null);
  const level = levelOf(notch);
  const imperial = general.units === 'imperial';
  const location = general.weatherLocation;
  const toggle = ({ key, label, description, under }: SwitchRow) => (
    <ToggleRow
      key={key}
      label={label}
      description={description}
      checked={notch[key]}
      disabled={under !== undefined && !notch[under]}
      onChange={(on) => setNotch(key, on)}
    />
  );

  useLayoutEffect(() => {
    setNothing(query !== '' && list.current?.querySelector('[role="group"]') === null);
  }, [query]);

  return (
    <SectionPage section="notch">
      <SearchBox query={query} onQuery={setQuery} />
      <Search.Provider value={query}>
        <div ref={list} className="flex flex-col gap-5">
          <Group title="Notch">
            {toggle({
              key: 'enabled',
              label: 'Use the notch',
              description: 'At the top of the screen, instead of the bar. Applies after a restart.',
            })}
            <SettingRow label="How much to show" description={LEVEL_TEXT[level]}>
              <Segmented
                label="How much to show"
                value={level}
                options={LEVELS.filter(
                  (each) =>
                    each.value !== 'custom' || level === 'custom' || notch.customShow !== '',
                )}
                onChange={(chosen) => {
                  // Clicking "Custom" again would save over its choices.
                  if (chosen !== level) setSeveral(atLevel(notch, chosen));
                }}
              />
            </SettingRow>
            <SettingRow
              label="How it opens"
              description="When the pointer rests on it, or only when you click."
            >
              <Segmented
                label="How it opens"
                value={notch.openOnClick ? 'click' : 'hover'}
                options={OPENS}
                onChange={(opens) => setNotch('openOnClick', opens === 'click')}
              />
            </SettingRow>
          </Group>

          <Group title="Appearance">
            <SettingRow label="Shape" description="A floating pill, or a notch on the top edge.">
              <Segmented
                label="Shape"
                value={notch.shape}
                options={SHAPES}
                onChange={(shape) => setNotch('shape', shape)}
              />
            </SettingRow>
            <SettingRow label="Glass" description="Smoked is easier to read; crystal is clearer.">
              <Segmented
                label="Glass"
                value={notch.glass}
                options={GLASS}
                onChange={(glass) => setNotch('glass', glass)}
              />
            </SettingRow>
            <SettingRow label="Pill size" description="When it is closed.">
              <SliderField
                label="Pill size"
                value={notch.pillScale}
                min={NOTCH_SCALE.min}
                max={NOTCH_SCALE.max}
                step={5}
                format={percent}
                onCommit={(size) => setNotch('pillScale', size)}
              />
            </SettingRow>
            <SettingRow label="Panel size" description="When it is open; it opens for a look.">
              <SliderField
                label="Panel size"
                value={notch.panelScale}
                min={NOTCH_SCALE.min}
                max={NOTCH_SCALE.max}
                step={5}
                format={percent}
                onCommit={(size) => setNotch('panelScale', size)}
              />
            </SettingRow>
            <Found find="Screen Where it stays monitor display">
              <ScreenRow />
            </Found>
            <SettingRow
              label="With other windows"
              description="Step aside: hidden while one is maximized or snapped under it. Alerts still drop."
            >
              <Segmented
                label="With other windows"
                value={notch.otherWindows}
                options={OTHER_WINDOWS}
                onChange={(otherWindows) => setNotch('otherWindows', otherWindows)}
              />
            </SettingRow>
            {toggle({
              key: 'capturable',
              label: 'Show in screenshots and screen sharing',
              description: 'Off: it is left out of captures and streams.',
            })}
          </Group>

          <Group title="Clock and weather">
            {toggle({
              key: 'hour12',
              label: '12-hour clock',
              description: '1:00 PM instead of 13:00.',
            })}
            <SettingRow label="Temperatures" description="°C or °F, as everywhere in Beekeeper.">
              <Segmented
                label="Temperatures"
                value={general.units}
                options={UNITS}
                onChange={(units) => setGeneral('units', units)}
              />
            </SettingRow>
            <SettingRow
              label="Weather city"
              description={
                location.mode === 'manual' && location.city !== ''
                  ? 'Emptied, the notch shows no weather; asking for it finds you by your IP address.'
                  : 'The notch needs a city. Asking for the weather finds you by your IP address.'
              }
            >
              <TextField
                label="Weather city"
                value={location.mode === 'manual' ? location.city : ''}
                placeholder="Where you are"
                validate={validateCity}
                onCommit={(city) =>
                  setGeneral('weatherLocation', { mode: city === '' ? 'auto' : 'manual', city })
                }
              />
            </SettingRow>
          </Group>

          <Group title="Pill">
            <Found find="Preview of the closed pill">
              <PillPreview />
            </Found>
            <Found find={`${PICK_WORDS} Up to four, in the order you turn them on`}>
              <PickRows />
            </Found>
            {toggle({
              key: 'musicInPill',
              label: 'Song in the pill',
              description: 'While music plays. Off: it keeps your picks.',
            })}
            <SettingRow label="AI limits" description="What is left, or what is used.">
              <Segmented
                label="AI limits"
                value={notch.aiLeft ? 'left' : 'used'}
                options={AI_LIMITS}
                onChange={(shown) => setNotch('aiLeft', shown === 'left')}
              />
            </SettingRow>
            <SettingRow
              label="Agent in the pill"
              description={
                notch.aiAgent === ''
                  ? 'Automatic: those in use. Pin one by clicking its card in the panel.'
                  : `Pinned: ${notch.aiAgent}.`
              }
            >
              <Button
                size="sm"
                disabled={notch.aiAgent === ''}
                onClick={() => setNotch('aiAgent', '')}
              >
                Automatic
              </Button>
            </SettingRow>
          </Group>

          <Group title="Panel tabs">{PAGES.map(toggle)}</Group>

          <Group title="Panel">
            <SettingRow label="Second slider" description="Below the volume on the Controls page.">
              <Segmented
                label="Second slider"
                value={notch.brightnessSlider ? 'brightness' : 'mic'}
                options={SECOND_SLIDERS}
                onChange={(slider) => setNotch('brightnessSlider', slider === 'brightness')}
              />
            </SettingRow>
            {PANEL.map(toggle)}
          </Group>

          <Group title="Bubbles beside the pill">{BUBBLES.map(toggle)}</Group>

          <Group title="Alerts">
            {TOASTS.map(toggle)}
            {ALERTS.map(toggle)}
            {status?.battery === false ? null : toggle(BATTERY)}
            <SettingRow label="Alert time" description="How long they stay.">
              <Segmented
                label="Alert time"
                value={notch.alertDuration}
                options={DURATIONS}
                onChange={(duration) => setNotch('alertDuration', duration)}
              />
            </SettingRow>
          </Group>

          <Group title="Games and full screen">
            {toggle(FULL_SCREEN)}
            <ShortcutRow {...CALL_KEY} status={status} />
            {toggle(FROM_THE_TOP)}
            {toggle({
              key: 'playtime',
              label: 'Game summary',
              description: 'After a game: how long you played and how hot the PC got.',
            })}
            <SettingRow
              label="Graphics card alarm"
              description={
                status?.gpuSensor === false
                  ? 'This PC gives no graphics card temperature, so it cannot warn.'
                  : 'Warns you above this temperature.'
              }
            >
              <SelectField
                label="Graphics card alarm"
                value={String(notch.gpuAlarm)}
                options={alarmOptions(notch.gpuAlarm, imperial)}
                onChange={(degrees) => setNotch('gpuAlarm', Number(degrees))}
              />
            </SettingRow>
            <SettingRow
              label="Processor alarm"
              description={
                status?.cpuSensor === false
                  ? 'Needs MSI Afterburner running: Windows gives no processor temperature.'
                  : 'Warns you above this temperature.'
              }
            >
              <SelectField
                label="Processor alarm"
                value={String(notch.cpuAlarm)}
                options={alarmOptions(notch.cpuAlarm, imperial)}
                onChange={(degrees) => setNotch('cpuAlarm', Number(degrees))}
              />
            </SettingRow>
          </Group>

          <Group title="Performance">
            <SettingRow
              label="Performance"
              description={
                status?.battery === false
                  ? 'Power saver draws fewer frames.'
                  : 'Power saver draws fewer frames; Automatic saves only on battery.'
              }
            >
              <Segmented
                label="Performance"
                value={
                  status?.battery === false && notch.performance === 'auto'
                    ? 'smooth'
                    : notch.performance
                }
                options={PERFORMANCE.filter(
                  (each) => each.value !== 'auto' || status?.battery !== false,
                )}
                onChange={(performance) => setNotch('performance', performance)}
              />
            </SettingRow>
            {toggle({
              key: 'liveGlass',
              label: 'Live glass',
              description: 'Shows what is behind it. Off uses less power.',
            })}
            {toggle({
              key: 'animations',
              label: 'Animations',
              description: 'Off: everything changes at once.',
            })}
            <Found find="Processor Memory CPU MB usage what Beekeeper uses now">
              <UsageRows />
            </Found>
          </Group>

          <Group title="AI agents">
            {toggle({
              key: 'agents',
              label: 'AI agents',
              description:
                'Bubbles for terminal agents. Connecting one writes a hook into its settings, asked first.',
            })}
            {notch.agents ? (
              <Found find={AGENT_WORDS}>
                <AgentRows />
              </Found>
            ) : null}
            {notch.agents ? AGENT_SWITCHES.map(toggle) : null}
            {toggle({
              key: 'alertAiLimits',
              label: 'AI limit alert',
              description: 'When an AI limit passes 90% used.',
            })}
          </Group>

          <Group title="Shortcuts">
            {SHORTCUTS.map((shortcut) => (
              <ShortcutRow key={shortcut.setting} {...shortcut} status={status} />
            ))}
          </Group>

          <Group title="Reset">
            <SettingRow
              label="Reset the notch"
              description="The notch back to how it came. Units, city and starting with Windows stay."
            >
              <ConfirmButton
                label="Reset"
                confirmLabel="Sure?"
                disarmAfterMs={3500}
                onConfirm={() => {
                  setSeveral(NotchSchema.parse({}));
                  return Promise.resolve();
                }}
              />
            </SettingRow>
          </Group>
        </div>
      </Search.Provider>
      {nothing ? <p className="px-1 text-[13px] text-fg-muted">No settings found.</p> : null}
    </SectionPage>
  );
}
