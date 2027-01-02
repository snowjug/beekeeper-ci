import {
  Segmented,
  SettingRow,
  SettingsGroup,
  type SegmentedOption,
} from '@renderer/components/forms';
import { accentHex } from '@shared/appearance/accent';
import { useSetter, useView } from '../context';
import { AccentPicker } from '../ui/AccentPicker';
import { SectionPage } from '../ui/SectionPage';
import { AppearancePreview } from './appearance/AppearancePreview';

const THEMES: readonly SegmentedOption<'system' | 'light' | 'dark'>[] = [
  { value: 'system', label: 'System', icon: 'display' },
  { value: 'light', label: 'Light', icon: 'sun' },
  { value: 'dark', label: 'Dark', icon: 'moon' },
];

export function AppearanceSection() {
  const { general } = useView();
  const setGeneral = useSetter('general');
  return (
    <SectionPage
      section="appearance"
      preview={
        <AppearancePreview
          theme={general.theme}
          accent={accentHex(general.accent, general.accentCustom)}
        />
      }
    >
      <SettingsGroup>
        <SettingRow label="Theme">
          <Segmented
            label="Theme"
            value={general.theme}
            options={THEMES}
            onChange={(theme) => setGeneral('theme', theme)}
          />
        </SettingRow>
        <SettingRow label="Accent color" stacked>
          <AccentPicker
            choice={general.accent}
            custom={general.accentCustom}
            onChoose={(accent) => setGeneral('accent', accent)}
            onType={(accentCustom) => setGeneral('accentCustom', accentCustom)}
          />
        </SettingRow>
      </SettingsGroup>
    </SectionPage>
  );
}
