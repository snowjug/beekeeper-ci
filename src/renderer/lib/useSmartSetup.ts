import { useCallback, useEffect, useRef, useState } from 'react';
import type { LlmAct, LlmChoice, LlmStatus } from '@shared/ipc/areas/llm.contract';

/** The setup of the smart model (`llm:*`), which only the Rust app has. */
export interface LlmBridge {
  status: () => Promise<LlmStatus>;
  use: (choice: LlmChoice) => Promise<LlmStatus>;
  act: (act: LlmAct) => Promise<LlmStatus>;
  cancel: () => Promise<LlmStatus>;
  onState: (listener: (status: LlmStatus) => void) => () => void;
}

export interface SmartSetupController {
  /** Null until the first status arrives. */
  status: LlmStatus | null;
  /** A choice is being set up (a key is checked first). */
  busy: boolean;
  /** What went wrong, in words for the user. */
  error: string | null;
  /** Sets the choice up; whether that worked. */
  use: (choice: LlmChoice) => Promise<boolean>;
  /** Lets the model do what is asked, or not. */
  act: (act: LlmAct) => void;
  cancel: () => void;
}

const STATUS_ERROR = 'Couldn’t check the smart answers right now.';
const USE_ERROR = 'That didn’t work. Please try again.';

const words = (failure: unknown, fallback: string): string =>
  failure instanceof Error && failure.message ? failure.message : fallback;

/** `llm` is null where there is no setup (the Electron app); it must not change between renders. */
export function useSmartSetup(llm: LlmBridge | null): SmartSetupController {
  const [status, setStatus] = useState<LlmStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const events = useRef(0);

  useEffect(() => {
    if (!llm) return;
    let alive = true;
    const off = llm.onState((next) => {
      events.current += 1;
      setStatus(next);
    });
    const seen = events.current;
    llm
      .status()
      .then((next) => {
        if (alive && events.current === seen) setStatus(next);
      })
      .catch(() => {
        if (alive) setError(STATUS_ERROR);
      });
    return () => {
      alive = false;
      off();
    };
  }, [llm]);

  const use = useCallback(
    async (choice: LlmChoice): Promise<boolean> => {
      if (!llm) return false;
      setBusy(true);
      setError(null);
      const seen = events.current;
      try {
        const next = await llm.use(choice);
        // A state that came meanwhile is newer than the answer (c-cor 072214 F4, c-adv 083604 F3).
        if (events.current === seen) setStatus(next);
        return true;
      } catch (failure) {
        setError(words(failure, USE_ERROR));
        return false;
      } finally {
        setBusy(false);
      }
    },
    [llm],
  );

  /** `act` and `cancel`: their answers too hold only if no newer state came meanwhile. */
  const change = useCallback((pending: (() => Promise<LlmStatus>) | null) => {
    if (!pending) return;
    const seen = events.current;
    pending()
      .then((next) => {
        if (events.current === seen) setStatus(next);
      })
      .catch((failure: unknown) => {
        // A newer state has come since: a failure of the old request says nothing about it.
        if (events.current === seen) setError(words(failure, USE_ERROR));
      });
  }, []);

  const act = useCallback(
    (wanted: LlmAct) => {
      setError(null);
      change(llm && (() => llm.act(wanted)));
    },
    [llm, change],
  );

  const cancel = useCallback(() => change(llm && (() => llm.cancel())), [llm, change]);

  return { status, busy, error, use, act, cancel };
}
