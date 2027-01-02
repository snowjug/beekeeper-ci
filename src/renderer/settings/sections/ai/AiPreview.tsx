/** Who answers, as set, live: a question and the model that takes it, and whether anything leaves this PC. */
import { useEffect, useState, type ReactNode } from 'react';
import { Button } from '@renderer/components/Button';
import type { LlmStatus } from '@shared/ipc/areas/llm.contract';
import type { SettingsView } from '@shared/ipc/types';
import { useController, useView } from '../../context';
import { formatLatency } from '../../lib/format';
import { PreviewStage } from '../../ui/PreviewStage';

export interface Answerer {
  answer: string;
  where: string;
}

const CLOUD: Record<string, { name: string; vendor: string }> = {
  openai: { name: 'ChatGPT', vendor: 'OpenAI' },
  gemini: { name: 'Gemini', vendor: 'Google' },
  anthropic: { name: 'Claude', vendor: 'Anthropic' },
  azure: { name: 'Azure OpenAI', vendor: 'Microsoft' },
};

const COMMANDS_ONLY: Answerer = {
  answer: 'I do the built-in commands.',
  where: 'Set up a smart model below to ask anything.',
};

/** The Rust app's smart model, by the state of its setup. */
export function nativeAnswerer(status: LlmStatus | null): Answerer {
  if (status === null) return { answer: 'One moment.', where: 'Checking the setup.' };
  const { chosen, local, localOnly, ollamaModel } = status;
  if (chosen === null || chosen === 'off') return COMMANDS_ONLY;
  if (chosen === 'local') {
    const total = local.totalBytes || 1;
    const where = {
      ready: 'Ready. Nothing leaves this PC.',
      starting: 'Starting.',
      downloading: `Downloading: ${Math.floor((local.receivedBytes / total) * 100)}%.`,
      missing: 'Not downloaded yet.',
      unsupported: 'This PC cannot run it.',
      error: local.message ?? 'It did not start.',
    }[local.state];
    return { answer: 'The model on this PC answers.', where };
  }
  if (chosen === 'ollama') {
    return {
      answer: `Ollama answers${ollamaModel ? ` with ${ollamaModel}` : ''}.`,
      where: 'On this PC.',
    };
  }
  const cloud = CLOUD[chosen];
  const name = cloud?.name ?? chosen;
  return {
    answer: `${name} answers.`,
    where: localOnly
      ? 'Kept on this PC: the cloud is not asked.'
      : `In the cloud: your question goes to ${cloud?.vendor ?? name}.`,
  };
}

function onThisPc(url: string): boolean {
  try {
    return ['localhost', '127.0.0.1', '[::1]'].includes(new URL(url).hostname);
  } catch {
    return false;
  }
}

/** The Electron app's first model in use: one of the list, or Azure OpenAI once it is set up. */
export function electronAnswerer(ai: SettingsView['ai']): Answerer & { provider: string | null } {
  const model = ai.llmProviders.find((provider) => provider.enabled);
  if (model) {
    return {
      provider: model.id,
      answer: `${model.label} answers with ${model.model}.`,
      where: onThisPc(model.baseUrl) ? 'On this PC.' : 'In the cloud.',
    };
  }
  if (ai.useAzureOpenAi && ai.openAiEndpoint !== '' && ai.openAiDeployment !== '') {
    return {
      provider: 'azure',
      answer: `Azure OpenAI answers with ${ai.openAiDeployment}.`,
      where: 'In the cloud.',
    };
  }
  return { provider: null, ...COMMANDS_ONLY };
}

export function AiPreview({ answer, where, action }: Answerer & { action?: ReactNode }) {
  return (
    <PreviewStage label="Who answers">
      <div className="flex flex-col gap-2 px-5 py-4 text-[13px] text-white">
        <p className="ml-auto w-fit max-w-[80%] rounded-[18px] bg-white/15 px-3.5 py-2">
          What can I cook tonight?
        </p>
        <p className="w-fit max-w-[80%] rounded-[18px] bg-[#2a74d9]/80 px-3.5 py-2 font-medium">
          {answer}
        </p>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <p role="status" className="text-[12px] text-white/75">
            {where}
          </p>
          {action}
        </div>
      </div>
    </PreviewStage>
  );
}

/** The Electron app's preview, which can try the model with a tiny question. */
export function ElectronAiPreview() {
  const { ai } = useView();
  const controller = useController();
  const { provider, answer, where } = electronAnswerer(ai);
  const [tried, setTried] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => setTried(null), [provider, answer]);
  const attempt = async (id: string): Promise<void> => {
    setBusy(true);
    const result = await controller.testProvider(id);
    setBusy(false);
    setTried(
      result.ok
        ? `It answered${result.latencyMs === undefined ? '' : ` in ${formatLatency(result.latencyMs)}`}.`
        : result.message,
    );
  };
  return (
    <AiPreview
      answer={answer}
      where={tried ?? where}
      action={
        provider === null ? undefined : (
          <Button size="sm" disabled={busy} onClick={() => void attempt(provider)}>
            Try it
          </Button>
        )
      }
    />
  );
}
