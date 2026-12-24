import { SmartSetup } from '@renderer/components/SmartSetup';
import type { SmartSetupController } from '@renderer/lib/useSmartSetup';
import { Reveal, ScreenFrame } from '../components/ScreenFrame';
import type { Direction } from '../navigation';

export function SmartScreen({
  direction,
  setup,
}: {
  direction: Direction;
  setup: SmartSetupController;
}) {
  return (
    <ScreenFrame
      direction={direction}
      width="wide"
      title={
        <>
          Make it <span className="bk-brand-text">smart</span>
        </>
      }
      description="Built-in commands work right away. Pick what answers everything else."
    >
      <Reveal className="mt-4 w-full">
        <SmartSetup setup={setup} />
      </Reveal>
    </ScreenFrame>
  );
}
