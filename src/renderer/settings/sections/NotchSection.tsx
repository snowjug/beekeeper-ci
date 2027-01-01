import {
  Segmented,
  SelectField,
  SettingRow,
  SettingsGroup,
  ToggleRow,
  type SegmentedOption,
  type SelectOption,
} from '@renderer/components/forms';
import type { NotchSettings } from '@shared/notch/settings';
import { useSectionUpdater, useSetter, useView } from '../context';
import { SliderField } from '../ui/fields';
import { SectionPage } from '../ui/SectionPage';
import { AgentRows } from './notch/AgentRows';
import { PickRows } from './notch/PickRows';
import { ScreenRow } from './notch/ScreenRow';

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

const SECOND_SLIDERS: readonly SegmentedOption<'mic' | 'brightness'>[] = [
  { value: 'mic', label: 'Microphone' },
  { value: 'brightness', label: 'Brightness' },
];

const AI_LIMITS: readonly SegmentedOption<'left' | 'used'>[] = [
  { value: 'left', label: 'Left' },
  { value: 'used', label: 'Used' },
];

const FEATURES: readonly SwitchRow[] = [
  {
    key: 'openOnClick',
    label: 'Open on click',
    description: 'Only a click opens it, not a resting pointer.',
  },
  {
    key: 'hideInFullscreen',
    label: 'Hide in full screen',
    description: 'Stays out of the way of games and videos.',
  },
  {
    key: 'callFromEdge',
    label: 'Call it back over videos',
    description: 'Push the pointer to the top centre. Never over a game.',
    under: 'hideInFullscreen',
  },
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
  {
    key: 'clipboard',
    label: 'Clipboard',
    description: 'The last things you copied, kept in memory only.',
  },
  { key: 'shelf', label: 'Shelf', description: 'Files you drag onto it wait there.' },
  {
    key: 'copyText',
    label: 'Copy text from the screen',
    description: 'Its button on the notch, and its shortcut.',
  },
];

const PAGES: readonly SwitchRow[] = [
  { key: 'pageHome', label: 'Home tab', description: 'What you picked for the pill, in large.' },
  { key: 'pageMedia', label: 'Media tab', description: 'What is playing, and its controls.' },
  { key: 'pageSystem', label: 'System tab', description: 'Use, temperatures and programs.' },
  { key: 'pageTimer', label: 'Timer tab', description: 'A countdown.' },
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
    key: 'alertBattery',
    label: 'Battery',
    description: 'Charger plugged in or out, and a low battery.',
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

const DURATIONS: readonly SegmentedOption<NotchSettings['alertDuration']>[] = [
  { value: 'short', label: 'Short' },
  { value: 'normal', label: 'Normal' },
  { value: 'long', label: 'Long' },
];

const PERFORMANCE: readonly SegmentedOption<NotchSettings['performance']>[] = [
  { value: 'auto', label: 'On battery' },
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

type ShortcutKey = 'keyPanel' | 'keyNotifications' | 'keyCopyText' | 'keyMicrophone' | 'keyAgents';

/** The combinations that the Rust app registers for each (`notch::keys`). */
const SHORTCUTS: readonly { key: ShortcutKey; label: string; ctrl: string; win: string }[] = [
  { key: 'keyPanel', label: 'Open the panel', ctrl: 'Ctrl+Alt+N', win: 'Win+Alt+N' },
  { key: 'keyNotifications', label: 'Notifications', ctrl: 'Ctrl+Alt+M', win: 'Win+Alt+J' },
  { key: 'keyCopyText', label: 'Copy text', ctrl: 'Ctrl+Alt+T', win: 'Win+Alt+C' },
  { key: 'keyMicrophone', label: 'Mute the microphone', ctrl: 'Ctrl+Alt+V', win: 'Win+Alt+V' },
  { key: 'keyAgents', label: 'Waiting agent', ctrl: 'Ctrl+Alt+A', win: 'Win+Alt+A' },
];

const ALARM_DEGREES: readonly number[] = [0, 60, 65, 70, 75, 80, 85, 90, 95, 100, 105, 110];

/** The fixed temperatures, plus the saved one when it is not one of them (so it is never shown wrong). */
function alarmOptions(current: number): SelectOption[] {
  const degrees = ALARM_DEGREES.includes(current)
    ? ALARM_DEGREES
    : [...ALARM_DEGREES, current].sort((a, b) => a - b);
  return degrees.map((value) => ({
    value: String(value),
    label: value === 0 ? 'Off' : `${value} °C`,
  }));
}

function percent(value: number): string {
  return `${value}%`;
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
  const { notch } = useView();
  const setNotch = useSetter('notch');
  const setSeveral = useSectionUpdater('notch');
  const level = levelOf(notch);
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

  return (
    <SectionPage section="notch">
      <SettingsGroup title="Appearance">
        {toggle({
          key: 'enabled',
          label: 'Use the notch',
          description: 'At the top of the screen, instead of the bar. Applies after a restart.',
        })}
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
        <SettingRow label="Performance" description="Power saver draws fewer frames.">
          <Segmented
            label="Performance"
            value={notch.performance}
            options={PERFORMANCE}
            onChange={(performance) => setNotch('performance', performance)}
          />
        </SettingRow>
        <SettingRow label="Pill size" description="When it is closed.">
          <SliderField
            label="Pill size"
            value={notch.pillScale}
            min={70}
            max={160}
            step={5}
            format={percent}
            onCommit={(size) => setNotch('pillScale', size)}
          />
        </SettingRow>
        <SettingRow label="Panel size" description="When it is open.">
          <SliderField
            label="Panel size"
            value={notch.panelScale}
            min={70}
            max={160}
            step={5}
            format={percent}
            onCommit={(size) => setNotch('panelScale', size)}
          />
        </SettingRow>
        <ScreenRow />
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
          key: 'hour12',
          label: '12-hour clock',
          description: '1:00 PM instead of 13:00.',
        })}
        {toggle({
          key: 'capturable',
          label: 'Show in screenshots and screen sharing',
          description: 'Off: it is left out of captures and streams.',
        })}
      </SettingsGroup>

      <SettingsGroup title="Panel">
        <PickRows />
        {toggle({
          key: 'musicInPill',
          label: 'Song in the pill',
          description: 'While music plays. Off: it keeps your picks.',
        })}
        <SettingRow label="Second slider" description="Below the volume on the Controls page.">
          <Segmented
            label="Second slider"
            value={notch.brightnessSlider ? 'brightness' : 'mic'}
            options={SECOND_SLIDERS}
            onChange={(slider) => setNotch('brightnessSlider', slider === 'brightness')}
          />
        </SettingRow>
        {toggle({
          key: 'lyrics',
          label: 'Lyrics',
          description: 'Looked up on lrclib.net by title and artist. Never in a private session.',
        })}
        <SettingRow label="AI limits" description="What is left, or what is used.">
          <Segmented
            label="AI limits"
            value={notch.aiLeft ? 'left' : 'used'}
            options={AI_LIMITS}
            onChange={(shown) => setNotch('aiLeft', shown === 'left')}
          />
        </SettingRow>
        {toggle({
          key: 'alertAiLimits',
          label: 'AI limit alert',
          description: 'When an AI limit passes 90% used.',
        })}
      </SettingsGroup>

      <SettingsGroup title="Notch features">
        <SettingRow label="How much to show" description={LEVEL_TEXT[level]}>
          <Segmented
            label="How much to show"
            value={level}
            options={LEVELS.filter(
              (each) => each.value !== 'custom' || level === 'custom' || notch.customShow !== '',
            )}
            onChange={(chosen) => {
              // Clicking "Custom" again would save over its choices.
              if (chosen !== level) setSeveral(atLevel(notch, chosen));
            }}
          />
        </SettingRow>
        {FEATURES.map(toggle)}
      </SettingsGroup>

      <SettingsGroup title="Panel tabs">{PAGES.map(toggle)}</SettingsGroup>

      <SettingsGroup title="Bubbles beside the pill">{BUBBLES.map(toggle)}</SettingsGroup>

      <SettingsGroup title="Alerts">
        {ALERTS.map(toggle)}
        <SettingRow label="Alert time" description="How long they stay.">
          <Segmented
            label="Alert time"
            value={notch.alertDuration}
            options={DURATIONS}
            onChange={(duration) => setNotch('alertDuration', duration)}
          />
        </SettingRow>
      </SettingsGroup>

      <SettingsGroup title="Games">
        {toggle({
          key: 'playtime',
          label: 'Game summary',
          description: 'After a game: how long you played and how hot the PC got.',
        })}
        <SettingRow label="Graphics card alarm" description="Warns you above this temperature.">
          <SelectField
            label="Graphics card alarm"
            value={String(notch.gpuAlarm)}
            options={alarmOptions(notch.gpuAlarm)}
            onChange={(degrees) => setNotch('gpuAlarm', Number(degrees))}
          />
        </SettingRow>
        <SettingRow label="Processor alarm" description="Warns you above this temperature.">
          <SelectField
            label="Processor alarm"
            value={String(notch.cpuAlarm)}
            options={alarmOptions(notch.cpuAlarm)}
            onChange={(degrees) => setNotch('cpuAlarm', Number(degrees))}
          />
        </SettingRow>
      </SettingsGroup>

      <SettingsGroup title="AI agents">
        {toggle({
          key: 'agents',
          label: 'AI agents',
          description:
            'Bubbles for terminal agents. Connecting one writes a hook into its settings, asked first.',
        })}
        {notch.agents ? <AgentRows /> : null}
        {notch.agents ? AGENT_SWITCHES.map(toggle) : null}
      </SettingsGroup>

      <SettingsGroup title="Shortcuts">
        {SHORTCUTS.map(({ key, label, ctrl, win }) => (
          <SettingRow key={key} label={label} description="From any program.">
            <SelectField
              label={label}
              value={notch[key]}
              options={[
                { value: 'off', label: 'Off' },
                { value: 'ctrl', label: ctrl },
                { value: 'win', label: win },
              ]}
              onChange={(chosen) => setNotch(key, chosen as NotchSettings[ShortcutKey])}
            />
          </SettingRow>
        ))}
        {toggle({
          key: 'keyFullScreen',
          label: 'Ctrl+Alt+N over full screen',
          description: 'Calls the notch over a game or video; only while one shows.',
        })}
      </SettingsGroup>
    </SectionPage>
  );
}
