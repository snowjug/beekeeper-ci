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
import { useSetter, useView } from '../context';
import { SliderField } from '../ui/fields';
import { SectionPage } from '../ui/SectionPage';
import { AgentRows } from './notch/AgentRows';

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
    key: 'clipboard',
    label: 'Clipboard',
    description: 'The last things you copied, kept in memory only.',
  },
  { key: 'shelf', label: 'Shelf', description: 'Files you drag onto it wait there.' },
  { key: 'downloads', label: 'Downloads bubble', description: 'Shows while files come down.' },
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
    under: 'alerts',
  },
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

/** The main screen, the pointer's, and the screen that was chosen by its name, if one was. */
function screenOptions(monitor: string): SelectOption[] {
  const options = [
    { value: '', label: 'Main screen' },
    { value: 'pointer', label: 'Follow the mouse' },
  ];
  if (options.some((option) => option.value === monitor)) return options;
  return [...options, { value: monitor, label: monitor }];
}

function percent(value: number): string {
  return `${value}%`;
}

/** The notch of the Rust app on Windows, which stands for the bar. */
export function NotchSection() {
  const { notch } = useView();
  const setNotch = useSetter('notch');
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
          description: 'At the top of the screen, instead of the bar.',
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
        <SettingRow label="Screen" description="Where it stays.">
          <SelectField
            label="Screen"
            value={notch.monitor}
            options={screenOptions(notch.monitor)}
            onChange={(monitor) => setNotch('monitor', monitor)}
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

      <SettingsGroup title="Notch features">{FEATURES.map(toggle)}</SettingsGroup>

      <SettingsGroup title="Alerts">{ALERTS.map(toggle)}</SettingsGroup>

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
      </SettingsGroup>
    </SectionPage>
  );
}
