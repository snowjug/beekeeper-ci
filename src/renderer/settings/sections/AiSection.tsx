import { useMemo } from 'react';
import { SettingsGroup } from '@renderer/components/forms';
import { More } from '@renderer/components/More';
import { SmartSetup } from '@renderer/components/SmartSetup';
import { inNativeApp } from '@renderer/lib/nativeApp';
import { useSmartSetup, type LlmBridge } from '@renderer/lib/useSmartSetup';
import { useController, useSettingsStore, useView } from '../context';
import { aiGroupsShown } from '../lib/routing';
import { InlineNotice } from '../ui/InlineNotice';
import { SectionPage } from '../ui/SectionPage';
import { AgentCard } from './ai/AgentCard';
import { AiPreview, ElectronAiPreview, nativeAnswerer } from './ai/AiPreview';
import { AzureOpenAiCard } from './ai/AzureOpenAiCard';
import { AzureSpeechCard } from './ai/AzureSpeechCard';
import { CustomBeesCard } from './ai/CustomBeesCard';
import { DriveCard } from './ai/DriveCard';
import { LanguageModelsCard } from './ai/LanguageModelsCard';
import { PersonalityCard } from './ai/PersonalityCard';
import { RoutingCard } from './ai/RoutingCard';
import { SpendingCard } from './ai/SpendingCard';

/** The settings of the card of the tasks: while a change of one did not reach the disk, the card stays with its words, though the new value would hide it. */
const TASK_SETTINGS = [
  'agentReadPages',
  'agentDeveloper',
  'agentDeveloperEdits',
  'developerFolder',
  'developerTestCommand',
  'agentPlugins',
  'guardianReview',
  'guardianReviewRequired',
] as const;

/** The Rust app: what answers beyond the built-in commands, set up in one step, and Azure Speech. */
function NativeAiSection() {
  const { bridge } = useController();
  const llm = useMemo<LlmBridge>(
    () => ({
      status: () => bridge.invoke('llm:status'),
      use: (choice) => bridge.invoke('llm:use', choice),
      act: (act) => bridge.invoke('llm:act', act),
      cancel: () => bridge.invoke('llm:cancel'),
      onState: (listener) => bridge.on('llm:state', listener),
    }),
    [bridge],
  );
  const setup = useSmartSetup(llm);
  return (
    <SectionPage section="ai" preview={<AiPreview {...nativeAnswerer(setup.status)} />}>
      <InlineNotice icon="lock">
        Built-in commands always work. A key is kept on this PC and sent only to its service.
      </InlineNotice>
      <SettingsGroup title="Smart answers">
        <div className="p-4">
          <SmartSetup setup={setup} />
        </div>
      </SettingsGroup>
      <AzureSpeechCard />
    </SectionPage>
  );
}

export function AiSection() {
  return inNativeApp() ? <NativeAiSection /> : <ElectronAiSection />;
}

function ElectronAiSection() {
  const { ai } = useView();
  const engine = useSettingsStore((store) => store.drive);
  const engineError = useSettingsStore((store) => store.driveError);
  // The screen engine may be on this PC: it is known to be, or its state could not be read, and then only its card
  // says so and offers to try again.
  const engineKept = engine === null ? engineError !== null : engine.state !== 'missing';
  // The words of a change of the bees that was refused are said on their card, so the card stays while they are there (a bee that was removed may be back at the next start).
  const beesFailed = useSettingsStore((store) => store.saveFailures['ai.customBees'] !== undefined);
  const taskFailed = useSettingsStore((store) =>
    TASK_SETTINGS.some((key) => store.saveFailures[`ai.${key}`] !== undefined),
  );
  const shown = aiGroupsShown(ai, engineKept, beesFailed);
  return (
    <SectionPage section="ai" preview={<ElectronAiPreview />}>
      <InlineNotice icon="lock">
        Keys are stored encrypted and sent only to their service.
        <More about="keys">
          Keys are stored encrypted on this PC (Windows DPAPI via Electron safeStorage). The windows
          of the app never see them: only Beekeeper&apos;s main process sends each key, to its own
          service. Everything works offline without them.
        </More>
      </InlineNotice>
      <AzureSpeechCard />
      <AzureOpenAiCard />
      <LanguageModelsCard />
      {shown.routing ? <RoutingCard /> : null}
      {shown.personality ? <PersonalityCard /> : null}
      {shown.agent || taskFailed ? <AgentCard /> : null}
      {shown.bees ? <CustomBeesCard /> : null}
      {shown.drive ? <DriveCard /> : null}
      <SpendingCard />
    </SectionPage>
  );
}
