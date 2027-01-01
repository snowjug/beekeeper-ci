/**
 * "Open in browser" on the card of a search that was made in a named browser opens that browser again, and not the default
 * one: from the card, through the bar's controller, to the handler of the main process.
 */
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { SearchCard } from '@shared/cards';
import { SearchCardView } from '@renderer/assistant/cards/simple';
import { ControllerContext } from '@renderer/assistant/context';
import { AssistantController } from '@renderer/assistant/controller';
import { webSearchCommand } from '@main/commands/apps-web/web-search';
import type { AppContext } from '@main/context';
import type { IpcRouter } from '@main/ipc/router';
import { createHarness, runCommand } from '../../main/commands/apps-web/support';
import { createBridge, voice } from './support';

const shell = vi.hoisted(() => ({ openExternal: vi.fn(), openPath: vi.fn() }));
vi.mock('electron', () => ({
  app: { getVersion: () => '1.0.0' },
  clipboard: { writeText: vi.fn() },
  nativeTheme: { shouldUseDarkColors: false },
  screen: {},
  shell,
  BrowserWindow: class {},
}));

const { registerCoreHandlers } = await import('@main/ipc/handlers');

type Handler = (input: unknown) => unknown;

describe('reopening a result from its card', () => {
  it('opens the browser that the request named', async () => {
    const handlers = new Map<string, Handler>();
    const router = {
      handle: (channel: string, handler: Handler) => {
        handlers.set(channel, handler);
      },
    };
    const openInBrowser = vi.fn(() => Promise.resolve(true));
    registerCoreHandlers(
      router as unknown as IpcRouter,
      {
        logger: {},
        models: { onProgress: vi.fn(), getStatus: vi.fn() },
        openInBrowser,
      } as unknown as AppContext,
    );
    const fake = createBridge({
      'app:openExternal': (input) => handlers.get('app:openExternal')?.(input),
    });
    const controller = new AssistantController(fake.bridge, voice());
    const result = await runCommand(
      webSearchCommand,
      { engine: 'bing', query: 'cats', browser: 'firefox' },
      createHarness(),
    );
    const card = result.cards[0] as SearchCard;
    render(
      <ControllerContext.Provider value={controller}>
        <SearchCardView card={card} index={0} />
      </ControllerContext.Provider>,
    );

    await userEvent.click(screen.getByRole('button', { name: 'Open in browser' }));

    await waitFor(() => expect(openInBrowser).toHaveBeenCalledWith('firefox', card.url));
    expect(shell.openExternal).not.toHaveBeenCalled();
  });
});
