import type { ComponentType } from 'react';
import { Button } from '@renderer/components/Button';
import { Icon } from '@renderer/components/Icon';
import { ToastHost } from '@renderer/components/Toast';
import { ToolsSection } from '@renderer/tools/ToolsSection';
import { useController, useSettingsStore } from './context';
import { useFullScreen } from './hooks/useFullScreen';
import { PANEL_ID, shownSections, tabId, type SettingsPage } from './lib/nav';
import { AboutSection } from './sections/AboutSection';
import { AiSection } from './sections/AiSection';
import { AppearanceSection } from './sections/AppearanceSection';
import { CaptureSection } from './sections/CaptureSection';
import { CircleSection } from './sections/CircleSection';
import { DashboardSection } from './sections/DashboardSection';
import { DictationSection } from './sections/DictationSection';
import { DoctorSection } from './sections/DoctorSection';
import { GeneralSection } from './sections/GeneralSection';
import { GuardianSection } from './sections/GuardianSection';
import { HiveSection } from './sections/HiveSection';
import { HotkeysSection } from './sections/HotkeysSection';
import { MemorySection } from './sections/MemorySection';
import { NotchSection } from './sections/NotchSection';
import { PrivacySection } from './sections/PrivacySection';
import { UpdatesSection } from './sections/UpdatesSection';
import { VoiceSection } from './sections/VoiceSection';
import { WorkflowsSection } from './sections/WorkflowsSection';
import { SideNav } from './SideNav';
import { TitleStrip } from './TitleStrip';
import { PageStack } from './ui/PageStack';
import { SettingsSkeleton } from './ui/Skeleton';

const SECTION_VIEWS: Record<SettingsPage, ComponentType> = {
  dashboard: DashboardSection,
  general: GeneralSection,
  appearance: AppearanceSection,
  notch: NotchSection,
  voice: VoiceSection,
  hotkeys: HotkeysSection,
  circle: CircleSection,
  capture: CaptureSection,
  dictation: DictationSection,
  tools: ToolsSection,
  ai: AiSection,
  memory: MemorySection,
  workflows: WorkflowsSection,
  hive: HiveSection,
  privacy: PrivacySection,
  doctor: DoctorSection,
  guardian: GuardianSection,
  updates: UpdatesSection,
  about: AboutSection,
};

function LoadFailed() {
  const controller = useController();
  const message = useSettingsStore((state) => state.loadError);
  return (
    <div
      role="alert"
      className="bk-glass-card mx-auto mt-10 flex max-w-md flex-col items-center gap-3 rounded-card p-8 text-center"
    >
      <span className="text-danger">
        <Icon name="error" size={28} />
      </span>
      <h1 className="font-display text-[18px] font-semibold text-fg">
        Could not load your settings
      </h1>
      <p className="text-[13px] leading-5 text-fg-muted">
        {message ?? 'Something went wrong while reading them.'} Your saved settings were not
        changed.
      </p>
      <Button variant="primary" icon="refresh" onClick={() => void controller.load()}>
        Try again
      </Button>
    </div>
  );
}

/** Settings window: draggable title strip, the rail of sections and the pages that push and pop beside it. */
export function App() {
  const controller = useController();
  const phase = useSettingsStore((state) => state.phase);
  const section = useSettingsStore((state) => state.section);
  const material = useSettingsStore((state) => state.info?.material);
  const platform = useSettingsStore((state) => state.info?.platform);
  const { fullScreen, setFullScreen } = useFullScreen();
  const SectionView = SECTION_VIEWS[section];
  const position = shownSections(platform).findIndex((entry) => entry.id === section);

  return (
    <div
      className={`bk-settings flex h-full flex-col text-fg ${material === 'none' ? 'bg-surface-solid' : ''}`}
    >
      <TitleStrip fullScreen={fullScreen} onFullScreen={setFullScreen} />
      <div className="flex min-h-0 flex-1">
        <SideNav
          section={section}
          platform={platform}
          onSelect={(next) => controller.navigate(next)}
        />
        <main className="flex min-w-0 flex-1">
          <div
            role="tabpanel"
            id={PANEL_ID}
            aria-labelledby={tabId(section)}
            className="flex min-w-0 flex-1"
          >
            {phase === 'ready' ? (
              <PageStack page={section} position={position}>
                <SectionView />
              </PageStack>
            ) : (
              <div className="min-w-0 flex-1 overflow-y-auto bg-surface-solid px-6 pt-3">
                {phase === 'loading' ? <SettingsSkeleton /> : <LoadFailed />}
              </div>
            )}
          </div>
        </main>
      </div>
      <ToastHost className="fixed bottom-5 left-1/2 z-50 flex -translate-x-1/2 flex-col items-center gap-2" />
    </div>
  );
}
