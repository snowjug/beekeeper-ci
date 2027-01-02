/**
 * The closed pill as the settings now make it, on a screen with example figures: LiquidNotch's settings show a live
 * preview of it.
 */
import { motion } from 'framer-motion';
import type { NotchPick, NotchSettings } from '@shared/notch/settings';
import { useView } from '../../context';
import { PreviewStage } from '../../ui/PreviewStage';

/** Example figures; °C, turned to °F with imperial units. */
const TEMPERATURES: Partial<Record<NotchPick, number>> = { gpu: 52, cpu: 48, weather: 21 };
const FIGURES: Record<Exclude<NotchPick, 'gpu' | 'cpu' | 'weather' | 'date'>, string> = {
  'gpu-load': '34%',
  'cpu-load': '18%',
  ram: 'RAM 46%',
  vram: 'VRAM 21%',
  watts: '38 W',
  network: '↓48 ↑6',
  battery: 'Battery 76%',
  'ai-usage': 'AI 42%',
};
/** A chip's load beside its temperature shares its label, as the glass draws them. */
const CHIP: Partial<Record<NotchPick, 'GPU' | 'CPU'>> = {
  gpu: 'GPU',
  'gpu-load': 'GPU',
  cpu: 'CPU',
  'cpu-load': 'CPU',
};

/** The picks as the pill writes them, in order. */
export function pillWords(
  picks: readonly NotchPick[],
  { imperial, today }: { imperial: boolean; today: Date },
): string[] {
  const words: string[] = [];
  picks.forEach((pick, at) => {
    const degrees = TEMPERATURES[pick];
    const figure =
      degrees !== undefined
        ? `${imperial ? Math.round((degrees * 9) / 5 + 32) : degrees}°`
        : pick === 'date'
          ? today.toLocaleDateString('en-GB', { weekday: 'short', day: 'numeric', month: 'short' })
          : FIGURES[pick as keyof typeof FIGURES];
    const chip = CHIP[pick];
    const before = picks[at - 1];
    if (chip && before !== undefined && CHIP[before] === chip && words.length > 0) {
      words[words.length - 1] += ` ${figure}`;
    } else {
      words.push(chip ? `${chip} ${figure}` : pick === 'weather' ? `☀ ${figure}` : figure);
    }
  });
  return words;
}

function clock(now: Date, hour12: boolean): string {
  return now.toLocaleTimeString('en-US', {
    hour: hour12 ? 'numeric' : '2-digit',
    minute: '2-digit',
    hourCycle: hour12 ? 'h12' : 'h23',
  });
}

const GLASS: Record<NotchSettings['glass'], string> = {
  smoked: 'bg-black/80 text-white ring-1 ring-white/15 backdrop-blur-md',
  crystal: 'bg-white/20 text-white ring-1 ring-white/45 backdrop-blur-md',
};

const SPRING = { type: 'spring', stiffness: 380, damping: 30 } as const;

/** Where it stays, in words. */
function place(monitor: string): string {
  if (monitor === '') return 'On the main screen';
  if (monitor === 'pointer') return 'On the screen with the mouse';
  return `On ${monitor}`;
}

export function PillPreview() {
  const { notch, general } = useView();
  const now = new Date();
  const words = pillWords(notch.picks, { imperial: general.units === 'imperial', today: now });
  const time = clock(now, notch.hour12);
  const floating = notch.shape === 'pill';
  return (
    <PreviewStage
      label="The notch as set"
      caption={`${place(notch.monitor)}. Closed, with example figures.`}
      className="h-40"
    >
      <div
        role="img"
        aria-label={`The closed pill: ${[time, ...words].join(', ')}`}
        className="flex h-full justify-center"
      >
        <motion.div
          transition={SPRING}
          initial={false}
          animate={{ scale: notch.pillScale / 100, y: floating ? 14 : 0 }}
          style={{ originY: 0 }}
          data-testid="notch-shape"
          data-shape={notch.shape}
          className={`flex h-9 items-center gap-3 self-start px-4 text-[13px] font-semibold whitespace-nowrap tabular-nums shadow-soft ${
            floating ? 'rounded-full' : 'rounded-b-[18px]'
          } ${GLASS[notch.glass]}`}
        >
          <motion.span layout="position">{time}</motion.span>
          {words.length > 0 ? <span aria-hidden className="h-4 w-px bg-white/25" /> : null}
          {words.map((word) => (
            <motion.span layout="position" key={word}>
              {word}
            </motion.span>
          ))}
        </motion.div>
      </div>
      <div
        aria-hidden
        className="absolute inset-x-0 bottom-0 flex h-6 items-center justify-center gap-1.5 bg-black/30 backdrop-blur-sm"
      >
        {[0, 1, 2, 3, 4].map((app) => (
          <span key={app} className="size-3 rounded-[3px] bg-white/35" />
        ))}
      </div>
    </PreviewStage>
  );
}
