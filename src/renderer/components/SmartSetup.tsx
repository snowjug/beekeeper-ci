import { useEffect, useId, useState, type FormEvent, type ReactNode } from 'react';
import { Button } from '@renderer/components/Button';
import { Segmented, SelectField } from '@renderer/components/forms';
import { Icon } from '@renderer/components/Icon';
import { Toggle } from '@renderer/components/Toggle';
import { formatBytes } from '@renderer/lib/format';
import type { SmartSetupController } from '@renderer/lib/useSmartSetup';
import { ChoiceCard } from '@renderer/onboarding/components/ChoiceCard';
import { ProgressBar } from '@renderer/settings/ui/ProgressBar';
import type { LlmChoice, LlmStatus } from '@shared/ipc/areas/llm.contract';

type Card = 'local' | 'key' | 'ollama' | 'off';
type Service = 'openai' | 'gemini' | 'anthropic' | 'azure';

const SERVICES: ReadonlyArray<{ value: Service; label: string; company: string }> = [
  { value: 'openai', label: 'OpenAI', company: 'OpenAI' },
  { value: 'gemini', label: 'Gemini', company: 'Google' },
  { value: 'anthropic', label: 'Claude', company: 'Anthropic' },
  { value: 'azure', label: 'Azure', company: 'your Azure resource' },
];

const serviceOf = (id: string | null) => SERVICES.find((service) => service.value === id);

/** An Ollama model that Ollama passes on to its own servers: one saved in the Electron app (`llm::passed_on`). */
const inOllamasCloud = (status: LlmStatus): boolean =>
  status.chosen === 'ollama' && /[:-]cloud$/i.test(status.ollamaModel ?? '');

/** The card of the choice in use; null for none, or for a model that was set up elsewhere. */
function cardOf(chosen: string | null): Card | null {
  if (chosen === 'local' || chosen === 'ollama' || chosen === 'off') return chosen;
  return serviceOf(chosen) ? 'key' : null;
}

const INPUT =
  'h-9 w-full rounded-control border border-line bg-sunken px-3 text-[14px] text-fg placeholder:text-fg-faint disabled:opacity-50';

function Done({ children }: { children: ReactNode }) {
  return (
    <p className="flex items-center gap-1.5 text-[13.5px] text-success">
      <Icon name="check" size={16} />
      {children}
    </p>
  );
}

function LocalPanel({ setup, status }: { setup: SmartSetupController; status: LlmStatus }) {
  const { local } = status;
  const start = () => void setup.use({ kind: 'local' });
  switch (local.state) {
    case 'downloading':
      return (
        <div className="flex items-center gap-3">
          <div className="min-w-0 flex-1">
            <ProgressBar
              label="Downloading the model"
              value={local.totalBytes > 0 ? local.receivedBytes / local.totalBytes : 0}
            />
            <p className="mt-1.5 text-[12.5px] text-fg-muted tabular-nums">
              {formatBytes(local.receivedBytes)} of {formatBytes(local.totalBytes)}
            </p>
            {local.message ? (
              <p role="status" className="text-[12.5px] text-fg-muted">
                {local.message}
              </p>
            ) : null}
          </div>
          <Button variant="secondary" size="sm" onClick={setup.cancel}>
            Cancel
          </Button>
        </div>
      );
    case 'starting':
      return <p className="text-[13.5px] text-fg-muted">Starting…</p>;
    case 'ready':
      return <Done>Ready. Your questions stay on this PC.</Done>;
    case 'error':
      return (
        <div className="flex items-center gap-3">
          <p role="alert" className="min-w-0 flex-1 text-[13.5px] text-danger">
            {local.message ?? 'It didn’t start.'}
          </p>
          <Button variant="secondary" size="sm" onClick={start}>
            Retry
          </Button>
        </div>
      );
    case 'missing':
      return status.chosen === 'local' && !setup.busy ? (
        <Button variant="secondary" size="sm" className="self-start" onClick={start}>
          Download
        </Button>
      ) : null;
    case 'unsupported':
      return null;
  }
}

function KeyPanel({ setup, status }: { setup: SmartSetupController; status: LlmStatus }) {
  const current = serviceOf(status.chosen);
  const [service, setService] = useState<Service>(current?.value ?? 'openai');
  const [key, setKey] = useState('');
  const [endpoint, setEndpoint] = useState('');
  const [deployment, setDeployment] = useState('');
  const azure = service === 'azure';
  const complete = key.trim() && (!azure || (endpoint.trim() && deployment.trim()));

  const submit = async (event: FormEvent): Promise<void> => {
    event.preventDefault();
    if (!complete) return;
    const taken = await setup.use(
      azure ? { kind: service, key, endpoint, deployment } : { kind: service, key },
    );
    if (taken) setKey('');
  };

  return (
    <div className="flex flex-col gap-2">
      {current ? <Done>Using {current.label}.</Done> : null}
      <form className="flex flex-col gap-2" onSubmit={(event) => void submit(event)}>
        <div className="flex gap-2">
          <div className="w-[150px] shrink-0">
            <SelectField
              label="Service"
              fullWidth
              value={service}
              options={SERVICES}
              onChange={(value) => setService(value as Service)}
            />
          </div>
          <input
            type="password"
            aria-label="Key"
            placeholder="Paste your key"
            autoComplete="off"
            spellCheck={false}
            maxLength={500}
            value={key}
            onChange={(event) => setKey(event.target.value)}
            className={INPUT}
          />
        </div>
        {azure ? (
          <div className="flex gap-2">
            <input
              aria-label="Azure address"
              placeholder="https://name.openai.azure.com"
              spellCheck={false}
              maxLength={300}
              value={endpoint}
              onChange={(event) => setEndpoint(event.target.value)}
              className={INPUT}
            />
            <input
              aria-label="Deployment"
              placeholder="Deployment"
              spellCheck={false}
              maxLength={64}
              value={deployment}
              onChange={(event) => setDeployment(event.target.value)}
              className={`${INPUT} max-w-[200px]`}
            />
          </div>
        ) : null}
        <div className="flex items-center gap-3">
          <Button type="submit" size="sm" disabled={setup.busy || !complete}>
            {setup.busy ? 'Checking…' : 'Use key'}
          </Button>
          <p className="text-[12.5px] text-fg-faint">
            Your questions go to {serviceOf(service)?.company}.
          </p>
        </div>
      </form>
    </div>
  );
}

function OllamaPanel({ setup, status }: { setup: SmartSetupController; status: LlmStatus }) {
  const configured = status.ollamaModel;
  // The configured one stays listed, though Ollama no longer has it.
  const models =
    configured && !status.ollama.includes(configured)
      ? [configured, ...status.ollama]
      : status.ollama;
  return (
    <div className="flex items-center gap-3">
      {models.length > 1 ? (
        <SelectField
          label="Model"
          value={configured ?? models[0] ?? ''}
          options={models.map((name) => ({ value: name, label: name }))}
          onChange={(model) => void setup.use({ kind: 'ollama', model })}
        />
      ) : null}
      {status.chosen === 'ollama' && !setup.busy ? (
        inOllamasCloud(status) ? (
          <p role="status" className="text-[12.5px] text-warning-text">
            {status.localOnly
              ? 'That model runs in Ollama’s cloud, so it isn’t used.'
              : 'That model runs in Ollama’s cloud: your questions go there.'}
          </p>
        ) : configured && status.ollama.includes(configured) ? (
          <Done>Ready.</Done>
        ) : (
          <p role="status" className="text-[12.5px] text-warning-text">
            {status.ollama.length === 0 ? 'Ollama isn’t running.' : 'That model isn’t on this PC.'}
          </p>
        )
      ) : null}
    </div>
  );
}

/** Whether what is asked is done, and not only answered: each step asked about first, or only the risky ones. */
function ActPanel({ setup, status }: { setup: SmartSetupController; status: LlmStatus }) {
  const picked = status.confirm === 'ask' || status.confirm === 'ask-risky';
  return (
    <div className="flex flex-col gap-2.5 rounded-card border border-line bg-raised px-3.5 py-3">
      <div className="flex items-center gap-3">
        <div className="min-w-0 flex-1">
          <p className="text-[14px] font-semibold text-fg">Do what you ask</p>
          <p className="text-[12.5px] text-fg-muted">
            {status.acts ? 'Opens, searches and changes things for you.' : 'Answers only.'}
          </p>
        </div>
        <Toggle
          label="Do what you ask"
          checked={status.acts}
          disabled={setup.busy}
          onChange={(on) => setup.act({ on })}
        />
      </div>
      {status.acts && !picked ? (
        // The choice below cannot show these: leaving them takes a press of a button, never of an arrow key.
        <div className="flex flex-wrap items-center gap-2">
          <p className="mr-auto text-[12.5px] text-warning-text">
            Guardian is set to {status.confirm === 'suggest' ? 'Suggest only' : 'your allow list'}.
          </p>
          <Button
            variant="secondary"
            size="sm"
            disabled={setup.busy}
            onClick={() => setup.act({ confirm: 'ask' })}
          >
            Ask every step
          </Button>
          <Button
            variant="secondary"
            size="sm"
            disabled={setup.busy}
            onClick={() => setup.act({ confirm: 'ask-risky' })}
          >
            Ask for risky steps
          </Button>
        </div>
      ) : null}
      {status.acts && picked ? (
        <div className="flex items-center gap-3">
          <p aria-hidden className="text-[12.5px] text-fg-muted">
            Confirm
          </p>
          <Segmented<LlmStatus['confirm']>
            label="Confirm"
            value={status.confirm}
            options={[
              { value: 'ask', label: 'Every step' },
              { value: 'ask-risky', label: 'Risky steps only' },
            ]}
            onChange={(confirm) => {
              if (confirm === 'ask' || confirm === 'ask-risky') setup.act({ confirm });
            }}
          />
        </div>
      ) : null}
    </div>
  );
}

/** "Keep questions on this PC", which the settings of the Electron app may have left on. */
function LocalOnly({ setup, status }: { setup: SmartSetupController; status: LlmStatus }) {
  const cloud = serviceOf(status.chosen) !== undefined;
  return (
    <div className="flex items-center gap-3 rounded-card border border-line bg-raised px-3.5 py-3">
      <div className="min-w-0 flex-1">
        <p className="text-[14px] font-semibold text-fg">Keep questions on this PC</p>
        {status.localOnly && cloud ? (
          <p role="status" className="text-[12.5px] text-warning-text">
            Your key isn’t used while this is on.
          </p>
        ) : null}
      </div>
      <Toggle
        label="Keep questions on this PC"
        checked={status.localOnly}
        disabled={setup.busy}
        onChange={(localOnly) => setup.act({ localOnly })}
      />
    </div>
  );
}

/** The Electron app's monthly limit, under which this app, which cannot count it, asks no model in the cloud. */
function Limit({ setup, limit }: { setup: SmartSetupController; limit: number }) {
  return (
    <div className="flex items-center gap-3 rounded-card border border-line bg-raised px-3.5 py-3">
      <p role="status" className="min-w-0 flex-1 text-[12.5px] text-warning-text">
        Your ${limit} monthly limit can’t be counted here, so cloud models aren’t used.
      </p>
      <Button
        variant="secondary"
        size="sm"
        disabled={setup.busy}
        onClick={() => setup.act({ removeLimit: true })}
      >
        Remove limit
      </Button>
    </div>
  );
}

/** The one-click choice of what answers beyond the built-in commands: the app's own model, a key, Ollama or nothing. */
export function SmartSetup({ setup }: { setup: SmartSetupController }) {
  const { status, error } = setup;
  const group = useId();
  const [open, setOpen] = useState<Card | null>(null);
  const chosen = status?.chosen;
  // A card opened here holds only until the choice changes, here or in the other setup window.
  useEffect(() => setOpen(null), [chosen]);
  const alert = error ? (
    <p role="alert" className="text-[13.5px] text-danger">
      {error}
    </p>
  ) : null;
  if (!status) return alert;

  const shown = open ?? cardOf(status.chosen);
  const unsupported = status.local.state === 'unsupported';
  const found = status.ollama.length > 0 || status.chosen === 'ollama';
  const cloud = serviceOf(status.chosen) !== undefined || inOllamasCloud(status);
  // A provider of the Electron app that has no card here may be one in the cloud, which its limit keeps off too.
  const limited = cloud || (status.chosen !== null && cardOf(status.chosen) === null);
  const select = (card: Card): void => {
    setOpen(card);
    // A choice that could not be made does not stay ticked: the one in use shows again, and it can be tried anew.
    const choose = (choice: LlmChoice): void =>
      void setup.use(choice).then((taken) => {
        if (!taken) setOpen(null);
      });
    if (card === 'local') choose({ kind: 'local' });
    if (card === 'off') choose({ kind: 'off' });
    const { ollamaModel, ollama } = status;
    const model = ollamaModel && ollama.includes(ollamaModel) ? ollamaModel : ollama[0];
    if (card === 'ollama' && model) choose({ kind: 'ollama', model });
  };

  return (
    <div className="flex w-full flex-col gap-3 text-left">
      <div role="radiogroup" aria-label="Smart answers" className="grid grid-cols-2 gap-3">
        <ChoiceCard
          group={group}
          value="local"
          title="On this PC"
          description={unsupported ? 'Not available on this computer' : 'Free and private'}
          meta={
            unsupported || status.local.state === 'ready'
              ? undefined
              : `${formatBytes(status.local.totalBytes)} download`
          }
          checked={shown === 'local'}
          disabled={unsupported || setup.busy}
          onSelect={() => select('local')}
        />
        <ChoiceCard
          group={group}
          value="key"
          title="My key"
          description="OpenAI, Gemini, Claude or Azure"
          checked={shown === 'key'}
          disabled={setup.busy}
          onSelect={() => select('key')}
        />
        {found ? (
          <ChoiceCard
            group={group}
            value="ollama"
            title="Ollama"
            description="Already on this PC"
            checked={shown === 'ollama'}
            disabled={setup.busy}
            onSelect={() => select('ollama')}
          />
        ) : null}
        <ChoiceCard
          group={group}
          value="off"
          title="Off"
          description="Built-in commands only"
          checked={shown === 'off'}
          disabled={setup.busy}
          onSelect={() => select('off')}
        />
      </div>
      {shown === 'local' ? <LocalPanel setup={setup} status={status} /> : null}
      {shown === 'key' ? <KeyPanel setup={setup} status={status} /> : null}
      {shown === 'ollama' ? <OllamaPanel setup={setup} status={status} /> : null}
      {status.chosen && status.chosen !== 'off' ? <ActPanel setup={setup} status={status} /> : null}
      {status.localOnly || cloud ? <LocalOnly setup={setup} status={status} /> : null}
      {limited && !status.localOnly && typeof status.limit === 'number' ? (
        <Limit setup={setup} limit={status.limit} />
      ) : null}
      {alert}
    </div>
  );
}
