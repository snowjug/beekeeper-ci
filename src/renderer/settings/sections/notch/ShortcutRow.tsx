/**
 * Which of the notch's shortcuts are chosen, as LiquidNotch lays them out: off, or one of two combinations, with a
 * warning under one that another program (or Beekeeper itself) already has.
 */
import { SelectField, SettingRow } from '@renderer/components/forms';
import type { NotchSettings } from '@shared/notch/settings';
import type { NotchStatus } from '@shared/ipc/areas/notch.contract';
import { useSetter, useView } from '../../context';
import { InlineNotice } from '../../ui/InlineNotice';

export type ShortcutKey =
  'keyPanel' | 'keyNotifications' | 'keyCopyText' | 'keyMicrophone' | 'keyAgents' | 'keyFullScreen';

/** What the row needs: the setting's combinations, as the Rust app registers them (`notch::keys`). */
export interface Shortcut {
  setting: ShortcutKey;
  label: string;
  description: string;
  ctrl: string;
  win: string;
  /** The switch that the shortcut serves: greyed out while that one is off. */
  under?: 'notifications' | 'copyText' | 'agents' | 'hideInFullscreen';
}

const WHY: Record<'taken' | 'beekeeper', string> = {
  taken: 'Already used by another program: choose another.',
  beekeeper: 'Beekeeper’s own shortcut uses it: choose another.',
};

export function ShortcutRow({
  setting,
  label,
  description,
  ctrl,
  win,
  under,
  status,
}: Shortcut & { status: NotchStatus | null }) {
  const { notch } = useView();
  const setNotch = useSetter('notch');
  const why = notch[setting] === 'off' ? undefined : status?.keys[setting];
  return (
    <SettingRow
      label={label}
      description={description}
      below={
        why ? (
          <InlineNotice tone="warning" live>
            {WHY[why]}
          </InlineNotice>
        ) : undefined
      }
    >
      <SelectField
        label={label}
        value={notch[setting]}
        disabled={under !== undefined && !notch[under]}
        options={[
          { value: 'off', label: 'Off' },
          { value: 'ctrl', label: ctrl },
          { value: 'win', label: win },
        ]}
        onChange={(chosen) => setNotch(setting, chosen as NotchSettings[ShortcutKey])}
      />
    </SettingRow>
  );
}
