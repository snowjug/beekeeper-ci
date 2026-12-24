import { render } from '@testing-library/react';
import { StrictMode } from 'react';
import { describe, expect, it, vi } from 'vitest';
import { Usable } from '@renderer/assistant/Usable';

describe('the bar saying that it can be used', () => {
  it('says it once, and only when its start is done', async () => {
    let done = (): void => undefined;
    const started = new Promise<void>((resolve) => {
      done = resolve;
    });
    const say = vi.fn();
    render(
      <StrictMode>
        <Usable started={started} say={say} />
      </StrictMode>,
    );
    await Promise.resolve();
    expect(say).not.toHaveBeenCalled();
    done();
    await vi.waitFor(() => expect(say).toHaveBeenCalledOnce());
  });
});
