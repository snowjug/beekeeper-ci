import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { runInNewContext } from 'node:vm';
import { describe, expect, it } from 'vitest';

const source = readFileSync(join(process.cwd(), 'native', 'ui', 'bridge.js'), 'utf8');

interface Bridge {
  on(channel: string, listener: (payload: unknown) => void): () => void;
  invoke(channel: string, input?: unknown): Promise<unknown>;
}

/** The Rust app's bridge on a stand-in for Tauri; `emit` is what the app sends, `commands` what the page asked for. */
function load(events: Array<[string, boolean]>, role = 'assistant') {
  const handlers = new Map<string, (event: { payload: unknown }) => void>();
  const current = {
    listen: (channel: string, handler: (event: { payload: unknown }) => void) => {
      handlers.set(channel, handler);
      return Promise.resolve();
    },
  };
  const commands: string[] = [];
  const sent: unknown[] = [];
  const window: Record<string, unknown> = {
    __BEEKEEPER__: { role, events },
    __TAURI__: {
      webviewWindow: { getCurrentWebviewWindow: () => current },
      core: {
        invoke: (command: string, args?: unknown) => {
          if (command.startsWith('ipc')) {
            commands.push(command);
            sent.push(args);
          }
          return Promise.resolve(null);
        },
      },
    },
  };
  runInNewContext(source, { window, console, queueMicrotask, atob, btoa });
  return {
    bridge: window['beekeeper'] as Bridge,
    emit: (channel: string, payload: unknown) => handlers.get(channel)?.({ payload }),
    commands,
    sent,
  };
}

describe('the bridge of the Rust app', () => {
  it('carries the audio of a live conversation both ways as base64', async () => {
    const { bridge, emit, sent } = load([['live:event', true]]);
    const samples = new Int16Array([1, -2, 32_767]);
    await bridge.invoke('live:audio', { session: 3, samples });
    const base64 = Buffer.from(samples.buffer).toString('base64');
    expect(sent).toEqual([{ channel: 'live:audio', input: { session: 3, samples: base64 } }]);
    const heard: { samples: Int16Array }[] = [];
    bridge.on('live:event', (event) => heard.push(event as { samples: Int16Array }));
    await Promise.resolve();
    emit('live:event', { session: 3, type: 'audio', responseId: 'r1', samples: base64 });
    expect(Array.from(heard[0]?.samples ?? [])).toEqual([1, -2, 32_767]);
  });
  it('answers a pin at once and in order, but copies and saves off the main thread', async () => {
    const { bridge, commands } = load([], 'pin');
    for (const type of ['move', 'copy', 'close', 'save']) {
      await bridge.invoke('pin:action', { type });
    }
    expect(commands).toEqual(['ipc', 'ipc_slow', 'ipc', 'ipc_slow']);
  });
  it('takes the turn of a question to a model in the order it came', async () => {
    const { bridge, commands } = load([], 'circle');
    await bridge.invoke('circle:askAi', {});
    await bridge.invoke('circle:stopAi', {});
    expect(commands).toEqual(['ipc', 'ipc']);
  });
  it('hands on the events that came before the page listened in their order, across channels', async () => {
    const { bridge, emit } = load([
      ['assistant:show', true],
      ['assistant:hide', true],
    ]);
    emit('assistant:show', 1);
    emit('assistant:hide', 2);
    emit('assistant:show', 3);
    const heard: string[] = [];
    bridge.on('assistant:show', (n) => heard.push(`show ${String(n)}`));
    bridge.on('assistant:hide', (n) => heard.push(`hide ${String(n)}`));
    await Promise.resolve();
    expect(heard).toEqual(['show 1', 'hide 2', 'show 3']);
    emit('assistant:hide', 4);
    expect(heard).toContain('hide 4');
  });
});
