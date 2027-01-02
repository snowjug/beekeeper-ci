/**
 * The AI agents that the notch can follow, under their switch: each is connected (a hook in the agent's own settings, asked first in a window of the system)
 * or disconnected. Shown only while AI agents are on, so that nothing of theirs is read before.
 */
import { Fragment, useEffect, useState } from 'react';
import { ToggleRow } from '@renderer/components/forms';
import type { NotchAgent, NotchAgentTool } from '@shared/ipc/areas/notch.contract';
import { useController } from '../../context';
import { friendlyError } from '../../lib/errors';
import { InlineNotice } from '../../ui/InlineNotice';

/** What went wrong, said under the agent that it is about, or under the switch of all when it is about none. */
interface Problem {
  tool: NotchAgentTool | null;
  message: string;
}

function aboutOf({ status, canAnswer }: NotchAgent): string {
  if (status === 'missing') return 'Not on this PC.';
  if (status === 'unreadable') return 'Its settings file cannot be read, so it is left alone.';
  return canAnswer
    ? 'Shows when it waits, and can be answered from the notch.'
    : 'Shows when it waits. Answer it in its own window.';
}

export function AgentRows() {
  const controller = useController();
  const [agents, setAgents] = useState<readonly NotchAgent[]>([]);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);

  useEffect(() => {
    let over = false;
    const load = async (): Promise<void> => {
      // Asked once the app has saved that AI agents are on.
      await controller.flush();
      if (over) return;
      const answer = await controller.bridge.invoke('notch:agents');
      if (!over) setAgents(answer.agents);
    };
    load().catch((error: unknown) => {
      controller.report('notch:agents', error);
      if (!over) {
        setProblem({ tool: null, message: friendlyError(error, 'The agents could not be read.') });
      }
    });
    return () => {
      over = true;
    };
  }, [controller]);

  const change = async (tool: NotchAgentTool, on: boolean, answers: boolean): Promise<void> => {
    setBusy(true);
    setProblem(null);
    try {
      const answer = await controller.bridge.invoke('notch:switchAgent', { tool, on, answers });
      setAgents(answer.agents);
      if (!answer.ok) setProblem({ tool, message: answer.message });
    } catch (error) {
      controller.report('notch:switchAgent', error);
      setProblem({ tool, message: friendlyError(error, 'It did not work.') });
    }
    setBusy(false);
  };

  const noticeOf = (tool: NotchAgentTool | null) =>
    problem !== null && problem.tool === tool ? (
      <InlineNotice tone="warning" live>
        {problem.message}
      </InlineNotice>
    ) : undefined;

  return (
    <>
      {noticeOf(null)}
      {agents.map((agent) => (
        <Fragment key={agent.tool}>
          <ToggleRow
            label={agent.name}
            description={aboutOf(agent)}
            checked={agent.status === 'on'}
            disabled={busy || agent.status === 'missing' || agent.status === 'unreadable'}
            // Claude Code asks in its own window too, so the notch may answer it from the start; Codex is asked apart.
            onChange={(on) => void change(agent.tool, on, on && agent.tool === 'claude')}
            below={noticeOf(agent.tool)}
          />
          {agent.tool === 'claude' && agent.status !== 'missing' ? (
            <ToggleRow
              label="Answer Claude Code from the notch"
              description="Allow or deny there too: its own window still asks, and the first answer counts."
              checked={agent.answers}
              disabled={busy || agent.status !== 'on'}
              onChange={(answers) => void change(agent.tool, true, answers)}
            />
          ) : null}
          {agent.tool === 'codex' && agent.status !== 'missing' ? (
            <ToggleRow
              label="Answer from the notch"
              description="While the notch waits (25 seconds at most), Codex does not ask in its own window."
              checked={agent.answers}
              disabled={busy || agent.status !== 'on'}
              onChange={(answers) => void change(agent.tool, true, answers)}
            />
          ) : null}
        </Fragment>
      ))}
    </>
  );
}
