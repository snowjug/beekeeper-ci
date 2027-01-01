/** What the Notch page asks of the app as it shows: what Beekeeper uses now, and which shortcuts are taken. */
import { useEffect, useState } from 'react';
import { SettingRow } from '@renderer/components/forms';
import type { NotchSettings } from '@shared/notch/settings';
import type { NotchStatus, NotchUsage } from '@shared/ipc/areas/notch.contract';
import { useController } from '../../context';

const EVERY_MS = 2000;

function Figure({ value }: { value: string }) {
  return <span className="text-[13px] font-medium text-fg tabular-nums">{value}</span>;
}

/** Its own live processor and memory, as LiquidNotch's settings show, while the page is in view. */
export function UsageRows() {
  const controller = useController();
  const [usage, setUsage] = useState<NotchUsage | null>(null);

  useEffect(() => {
    let over = false;
    const look = (): void => {
      if (document.hidden) return;
      controller.bridge.invoke('notch:usage').then(
        (answer) => {
          if (!over) setUsage(answer);
        },
        (error: unknown) => controller.report('notch:usage', error),
      );
    };
    look();
    const timer = window.setInterval(look, EVERY_MS);
    return () => {
      over = true;
      window.clearInterval(timer);
    };
  }, [controller]);

  const cpu = usage?.cpu ?? null;
  const mb = usage?.mb ?? 0;
  return (
    <>
      <SettingRow label="Processor" description="What Beekeeper uses of it now.">
        <Figure value={cpu === null ? '…' : `${cpu.toFixed(1)}%`} />
      </SettingRow>
      <SettingRow label="Memory" description="Its own, and of the programs it runs.">
        <Figure value={mb > 0 ? `${Math.round(mb)} MB` : '…'} />
      </SettingRow>
    </>
  );
}

/** The app's word on the shortcuts and this PC, asked again once a change that may move it is saved. */
export function useNotchStatus(notch: NotchSettings): NotchStatus | null {
  const controller = useController();
  const [status, setStatus] = useState<NotchStatus | null>(null);
  const moves = [
    notch.keyPanel,
    notch.keyNotifications,
    notch.keyCopyText,
    notch.keyMicrophone,
    notch.keyAgents,
    notch.keyFullScreen,
    notch.notifications,
    notch.copyText,
    notch.agents,
    notch.hideInFullscreen,
  ].join();

  useEffect(() => {
    let over = false;
    const ask = async (): Promise<void> => {
      await controller.flush();
      if (over) return;
      const answer = await controller.bridge.invoke('notch:status');
      if (!over) setStatus(answer);
    };
    ask().catch((error: unknown) => controller.report('notch:status', error));
    return () => {
      over = true;
    };
  }, [controller, moves]);

  return status;
}
