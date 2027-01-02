/**
 * The closed pill as the settings now make it, with example figures: LiquidNotch's settings show a live preview of it
 * above the choice of what it holds.
 */
import type { NotchPick, NotchSettings } from '@shared/notch/settings';
import { useView } from '../../context';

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
  smoked: 'bg-black/85 text-white',
  crystal: 'bg-white/25 text-white ring-1 ring-white/40 backdrop-blur-md',
};

export function PillPreview() {
  const { notch, general } = useView();
  const now = new Date();
  const words = pillWords(notch.picks, { imperial: general.units === 'imperial', today: now });
  const time = clock(now, notch.hour12);
  const shape = notch.shape === 'pill' ? 'mt-2.5 rounded-full' : 'rounded-b-2xl';
  return (
    <div className="px-4 py-3">
      <div
        role="img"
        aria-label={`The closed pill: ${[time, ...words].join(', ')}`}
        className="flex h-16 justify-center overflow-hidden rounded-control bg-gradient-to-br from-sky-700 via-indigo-600 to-fuchsia-700"
      >
        <div
          style={{ zoom: notch.pillScale / 100 }}
          className={`flex h-9 items-center gap-3 px-4 text-[13px] font-semibold whitespace-nowrap tabular-nums shadow-soft ${shape} ${GLASS[notch.glass]}`}
        >
          <span>{time}</span>
          {words.length > 0 ? <span aria-hidden className="h-4 w-px bg-white/25" /> : null}
          {words.map((word) => (
            <span key={word}>{word}</span>
          ))}
        </div>
      </div>
      <p className="mt-1.5 text-[12px] text-fg-muted">As it looks closed, with example figures.</p>
    </div>
  );
}
