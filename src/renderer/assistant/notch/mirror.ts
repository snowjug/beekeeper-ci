/**
 * The Rust app on Windows shows the bar in its notch: this page stays its brain (the bar's window is kept out of sight)
 * and sends the glass what it shows; clicks on the glass come back and do what the bar's own buttons do.
 */
import type { NotchAction } from '@shared/ipc/areas/notch.contract';
import type { Card } from '@shared/cards';
import type { Bridge } from '@shared/ipc/bridge';
import type { AssistantController } from '../controller';
import type { useAssistantStore } from '../store';
import { notchView } from './view';

export interface NotchDeps {
  bridge: Bridge<'assistant'>;
  store: typeof useAssistantStore;
  controller: Pick<
    AssistantController,
    'confirm' | 'cancelConfirm' | 'cancelTimer' | 'runAction' | 'openUrl' | 'copyCard' | 'close'
  >;
  /** The bar's microphone button. */
  toggleListening: () => void;
}

/** What a button of the glass does with the latest card. */
export function pressed(id: string, card: Card | undefined, deps: NotchDeps): void {
  const { controller, store } = deps;
  if (id === 'notice') {
    store.getState().notice?.onAction?.();
    return;
  }
  if (!card) return;
  if (id === 'confirm' && card.kind === 'confirm') void controller.confirm(card.confirmId);
  else if (id === 'deny' && 'confirmId' in card) void controller.cancelConfirm(card.confirmId);
  else if (id === 'cancel-timer' && card.kind === 'timer') void controller.cancelTimer(card);
  else if (id === 'search' && card.kind === 'search') void controller.openUrl(card.url);
  else if (id === 'open' && card.openUrl) void controller.openUrl(card.openUrl);
  else if (id === 'copy') void controller.copyCard(card);
  else if (id.startsWith('action:')) {
    const action = card.actions?.[Number(id.slice('action:'.length))];
    if (action) void controller.runAction(action);
  }
}

/** Keeps the glass showing what the bar shows. Returns what ends it. */
export function mirrorToNotch(deps: NotchDeps): () => void {
  const { bridge, store } = deps;
  let sent = '';
  let queued = false;
  const send = (): void => {
    queued = false;
    const view = notchView(store.getState());
    const text = JSON.stringify(view);
    if (text === sent) return;
    sent = text;
    void bridge.invoke('notch:voice', view).catch(() => undefined);
  };
  // Changes that come together are sent once.
  const stopWatching = store.subscribe(() => {
    if (queued) return;
    queued = true;
    queueMicrotask(send);
  });
  const stopHearing = bridge.on('notch:action', (action: NotchAction) => {
    if (action.type === 'cancel') void deps.controller.close('escape');
    else if (action.type === 'listen') deps.toggleListening();
    else pressed(action.id, store.getState().cards.at(-1), deps);
  });
  send();
  return () => {
    stopWatching();
    stopHearing();
  };
}
