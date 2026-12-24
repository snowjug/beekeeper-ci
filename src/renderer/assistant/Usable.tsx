import { useEffect } from 'react';

/** Calls `say` once the page's start is done and the page is drawn: from then on it can be used. */
export function Usable({ started, say }: { started: Promise<unknown>; say: () => void }): null {
  useEffect(() => {
    let live = true;
    void started.then(() => {
      if (live) say();
    });
    return () => {
      live = false;
    };
  }, [started, say]);
  return null;
}
