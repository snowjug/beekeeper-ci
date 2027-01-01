/** Where the notch stays: the main screen, the pointer's, or one of this PC's screens. */
import { useEffect, useState } from 'react';
import { SelectField, SettingRow, type SelectOption } from '@renderer/components/forms';
import type { NotchScreen } from '@shared/ipc/areas/notch.contract';
import { useController, useSetter, useView } from '../../context';

function screenOptions(monitor: string, screens: readonly NotchScreen[]): SelectOption[] {
  const options = [
    { value: '', label: 'Main screen' },
    { value: 'pointer', label: 'Follow the mouse' },
    // A setting may hold a screen's name instead of its id.
    ...screens.map(({ id, name }) => ({ value: monitor === name ? name : id, label: name })),
  ];
  if (options.some((option) => option.value === monitor)) return options;
  return [...options, { value: monitor, label: monitor }];
}

export function ScreenRow() {
  const controller = useController();
  const { notch } = useView();
  const setNotch = useSetter('notch');
  const [screens, setScreens] = useState<readonly NotchScreen[]>([]);

  useEffect(() => {
    let over = false;
    controller.bridge.invoke('notch:screens').then(
      (answer) => {
        if (!over) setScreens(answer.screens);
      },
      (error: unknown) => controller.report('notch:screens', error),
    );
    return () => {
      over = true;
    };
  }, [controller]);

  return (
    <SettingRow label="Screen" description="Where it stays.">
      <SelectField
        label="Screen"
        value={notch.monitor}
        options={screenOptions(notch.monitor, screens)}
        onChange={(monitor) => setNotch('monitor', monitor)}
      />
    </SettingRow>
  );
}
