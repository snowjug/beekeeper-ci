// `window.beekeeper` on Tauri: the role, `invoke` and `on` that the preload of the Electron app gives (src/preload/_bridge.ts).
// Run before the page. The app sets `window.__BEEKEEPER__` with the window's role and the events it may receive first.
(() => {
  // These can take a while: the app answers them off its main thread.
  const slow = new Set([
    'assistant:submit',
    'assistant:cancelTimer',
    'assistant:confirm',
    'assistant:cancelPending',
    'assistant:cardAction',
    'focus:programs',
    'clipboard:status',
    'clipboard:clear',
    'app:openExternal',
    'app:copyText',
    'capture:start',
    'studio:copy',
    'studio:copyText',
    'studio:searchText',
    'studio:save',
    'studio:pin',
    'studio:scroll',
    'studio:wallpaper',
    'studio:share',
    'studio:assist',
    'studio:delete',
    'studio:openFolder',
    'circle:ocr',
    'circle:tap',
    'circle:copyImage',
    'circle:saveImage',
    'circle:searchImage',
    'circle:openText',
    'circle:smartAction',
    'circle:translate',
    'speech:removePack',
    'voice:modelRemove',
    'settings:update',
    'hotkeys:set',
    'privacy:clearNotes',
    'memory:view',
    'memory:edit',
    'memory:forget',
    'memory:forgetAll',
    'memory:startFresh',
    'doctor:live',
    'doctor:check',
    'doctor:checkUnderWay',
    'doctor:pendingCheck',
    'doctor:memory',
    'doctor:forgetMemory',
    'doctor:history',
    'doctor:removeHistory',
    'doctor:fix',
    'notch:agents',
    'notch:switchAgent',
    'notch:usage',
    'notch:status',
    'guardian:audit',
    'guardian:verifyAudit',
    'guardian:clearAudit',
    'guardian:stop',
    'workflows:view',
    'workflows:run',
    'workflows:delete',
    'workflows:clear',
    'workflows:setPhrase',
    'workflows:export',
    'workflows:import',
    'workflows:repair',
    'workflows:startFresh',
    'workflows:clearHistory',
    'workflows:startFreshHistory',
    'workflows:record',
    'workflows:reviewRecording',
    'workflows:discardRecording',
    'workflows:editable',
    'workflows:edit',
    'onboarding:finish',
    'llm:status',
    'llm:use',
    'llm:act',
    'llm:cancel',
    'live:start',
    'ai:setKey',
    'ai:clearKey',
    'ai:test',
    'updates:check',
    'updates:install',
    // These build a window, which WebView2 can't do while it waits for the answer on its own thread.
    'window:openSettings',
    'window:openOnboarding',
  ]);
  // A pin's copy and save take a while; its other actions are answered at once and in order, so that a move or a
  // close is never overtaken, and a close holds back a copy still waiting for the clipboard.
  const takesLong = (channel, input) =>
    channel === 'pin:action' ? input?.type === 'copy' || input?.type === 'save' : slow.has(channel);
  const { role, events } = window.__BEEKEEPER__;
  const keeps = new Map(events);
  const BACKLOG_LIMIT = 32;
  const listeners = new Map();
  const subscribed = new Set();
  const tauri = window.__TAURI__;
  const current = tauri.webviewWindow.getCurrentWebviewWindow();

  // Audio goes as bytes, not as JSON: a recording as its samples, the voice as a length, its description and its samples.
  // A live conversation's goes both ways as base64, as its service takes it.
  const bytesOf = (samples) =>
    new Uint8Array(samples.buffer, samples.byteOffset, samples.byteLength);
  const base64Of = (samples) => btoa(String.fromCharCode(...bytesOf(samples)));
  const samplesOf = (base64) =>
    new Int16Array(Uint8Array.from(atob(base64), (byte) => byte.charCodeAt(0)).buffer);
  const heard = (channel, payload) =>
    channel === 'live:event' && payload?.type === 'audio'
      ? { ...payload, samples: samplesOf(payload.samples) }
      : payload;
  const speech = {
    'live:audio': ({ session, samples }) =>
      tauri.core.invoke('ipc', {
        channel: 'live:audio',
        input: { session, samples: base64Of(samples) },
      }),
    'speech:transcribe': ({ samples, language }) =>
      tauri.core.invoke(
        'speech_transcribe',
        bytesOf(samples),
        language ? { headers: { language } } : undefined,
      ),
    'dictation:submit': ({ samples }) => tauri.core.invoke('dictation_submit', bytesOf(samples)),
    'speech:synthesize': (input) =>
      tauri.core.invoke('speech_synthesize', { input }).then((answer) => {
        const bytes = new Uint8Array(answer);
        const length = new DataView(bytes.buffer).getUint32(0, true);
        const about = JSON.parse(new TextDecoder().decode(bytes.subarray(4, 4 + length)));
        return { ...about, data: bytes.slice(4 + length).buffer };
      }),
  };
  const call = (channel, input) => {
    if (speech[channel]) return speech[channel](input);
    const command = takesLong(channel, input) ? 'ipc_slow' : 'ipc';
    return tauri.core.invoke(command, { channel, input: input ?? null });
  };

  const deliver = (channel, payload) => {
    for (const listener of [...(listeners.get(channel) ?? [])]) {
      try {
        listener(payload);
      } catch (error) {
        console.error(`Listener for ${channel} failed`, error);
      }
    }
  };

  // Events that come before the page listens are kept for it in the order that they came, across the channels: a show, a
  // hide and a show must not be heard as two shows and a hide. The app sends none before this says it is ready.
  let early = [];
  const flush = () => {
    const waiting = early;
    early = [];
    for (const event of waiting) {
      if ((listeners.get(event.channel)?.size ?? 0) > 0) deliver(event.channel, event.payload);
      else early.push(event);
    }
  };
  Promise.all(
    events.map(([channel]) =>
      current.listen(channel, ({ payload: sent }) => {
        const payload = heard(channel, sent);
        if ((listeners.get(channel)?.size ?? 0) > 0) return deliver(channel, payload);
        if (subscribed.has(channel) || !keeps.get(channel)) return undefined;
        early.push({ channel, payload });
        const kept = early.filter((event) => event.channel === channel);
        if (kept.length > BACKLOG_LIMIT) early.splice(early.indexOf(kept[0]), 1);
        return undefined;
      }),
    ),
  ).then(() => tauri.core.invoke('bridge_ready'));

  Object.defineProperty(window, 'beekeeper', {
    value: Object.freeze({
      role,
      invoke(channel, input) {
        return call(channel, input).catch((error) => {
          throw new Error(String(error));
        });
      },
      on(channel, listener) {
        if (!keeps.has(channel)) throw new Error(`IPC event not permitted for ${role}: ${channel}`);
        const set = listeners.get(channel) ?? new Set();
        set.add(listener);
        listeners.set(channel, set);
        subscribed.add(channel);
        // After the page has subscribed to all that it listens to at once.
        if (early.length > 0) queueMicrotask(flush);
        return () => set.delete(listener);
      },
      usable() {
        tauri.core.invoke('page_usable');
      },
    }),
  });
})();
