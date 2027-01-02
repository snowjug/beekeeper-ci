// Created by Beekeeper: the notch shows when the agent waits for you.
// Switch it off in Beekeeper's settings, or delete this file.
// Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).
import { spawn } from 'node:child_process';

const EXE = '@EXE@';

function tell(what, id, folder) {
  try {
    const hook = spawn(EXE, ['--agent-hook', '@AGENT@', what], {
      stdio: ['pipe', 'ignore', 'ignore'],
      windowsHide: true,
    });
    hook.on('error', () => {});
    hook.stdin.on('error', () => {});
    hook.stdin.end(JSON.stringify({ session_id: id, cwd: folder }));
  } catch {
    // The agent goes on either way.
  }
}

export const Beekeeper = async ({ directory }) => {
  // Open questions, each told after a moment: one that is allowed on its own is never shown.
  const open = new Map();
  const close = (id) => {
    const question = open.get(id);
    if (!question) return;
    open.delete(id);
    clearTimeout(question.timer);
    if (question.told) tell('done', id, directory);
  };
  return {
    event: async ({ event }) => {
      const about = event?.properties ?? {};
      if (event?.type === 'permission.asked' || event?.type === 'question.asked') {
        const question = { session: about.sessionID, told: false };
        question.timer = setTimeout(() => {
          question.told = true;
          tell('ask', about.id, directory);
        }, 300);
        open.set(about.id, question);
      } else if (/^(permission|question)\.(replied|rejected)$/.test(event?.type)) {
        close(about.requestID);
      } else if (event?.type === 'session.idle' || event?.type === 'session.error') {
        for (const [id, question] of [...open]) if (question.session === about.sessionID) close(id);
      }
    },
  };
};
