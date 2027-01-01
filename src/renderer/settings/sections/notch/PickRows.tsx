/**
 * What the pill shows beside the clock and Home shows large: up to four picks, kept in the order they were turned on, each
 * with its place.
 */
import { SettingRow, StatusPill, ToggleRow } from '@renderer/components/forms';
import { MAX_NOTCH_PICKS, NOTCH_PICKS, type NotchPick } from '@shared/notch/settings';
import { useSetter, useView } from '../../context';

const NAMES: Record<NotchPick, string> = {
  gpu: 'GPU temperature',
  cpu: 'CPU temperature',
  'gpu-load': 'GPU load',
  'cpu-load': 'CPU load',
  ram: 'RAM',
  vram: 'VRAM',
  watts: 'GPU watts',
  network: 'Network',
  weather: 'Weather',
  date: 'Date',
  battery: 'Battery',
  'ai-usage': 'AI agent',
};

const TITLE = 'In the pill and on Home';

/** What the search finds the picks by. */
export const PICK_WORDS = [TITLE, ...Object.values(NAMES)].join(' ');

export function PickRows() {
  const { picks } = useView().notch;
  const setNotch = useSetter('notch');
  const full = picks.length >= MAX_NOTCH_PICKS;

  return (
    <SettingRow
      stacked
      label={TITLE}
      description={
        full
          ? 'Four at most: turn one off to choose another.'
          : 'Up to four, in the order you turn them on.'
      }
    >
      <div role="group" aria-label={TITLE} className="-mx-4 grid grid-cols-2">
        {NOTCH_PICKS.map((pick) => {
          const place = picks.indexOf(pick) + 1;
          return (
            <ToggleRow
              key={pick}
              label={NAMES[pick]}
              status={place > 0 ? <StatusPill icon={null}>{place}</StatusPill> : undefined}
              checked={place > 0}
              disabled={place === 0 && full}
              onChange={(on) =>
                setNotch('picks', on ? [...picks, pick] : picks.filter((other) => other !== pick))
              }
            />
          );
        })}
      </div>
    </SettingRow>
  );
}
