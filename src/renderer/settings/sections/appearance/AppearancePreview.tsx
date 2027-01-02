/** The window as the theme and accent make it, in light and dark side by side, as they change. */
import type { CSSProperties } from 'react';
import { Icon } from '@renderer/components/Icon';
import {
  ACCENT_PROPERTIES,
  accentTokens,
  type AccentTokens,
  type Theme,
} from '@shared/appearance/accent';
import { PreviewStage } from '../../ui/PreviewStage';

/** The custom properties of an accent in `theme`; none where the stylesheet already holds them. */
export function accentStyle(hex: string, theme: Theme): CSSProperties {
  const tokens = accentTokens(hex, theme);
  if (!tokens) return {};
  const names = Object.keys(ACCENT_PROPERTIES) as (keyof AccentTokens)[];
  return Object.fromEntries(
    names.map((name) => [ACCENT_PROPERTIES[name], tokens[name]]),
  ) as CSSProperties;
}

function Look({ theme, chosen, accent }: { theme: Theme; chosen: boolean; accent: string }) {
  return (
    <div
      data-theme={theme}
      data-testid={`look-${theme}`}
      data-chosen={chosen}
      style={accentStyle(accent, theme)}
      className={`min-w-0 flex-1 rounded-[14px] bg-surface-solid p-3 text-fg shadow-soft ring-2 transition-[box-shadow,transform] duration-[var(--bk-dur-base)] ${
        chosen ? 'ring-accent' : 'scale-[0.96] ring-transparent'
      }`}
    >
      <p className="text-[11px] font-semibold text-fg-muted">
        {theme === 'light' ? 'Light' : 'Dark'}
      </p>
      <div className="mt-2 flex items-center gap-2 rounded-full bg-raised px-2 py-1.5">
        <span className="flex size-6 shrink-0 items-center justify-center rounded-full bg-accent text-accent-contrast">
          <Icon name="mic" size={13} />
        </span>
        <span className="min-w-0 flex-1 truncate text-[12px] text-fg-muted">Ask me anything</span>
        <span className="shrink-0 rounded-full bg-honey/30 px-2 py-0.5 text-[11px] font-semibold">
          Listening
        </span>
      </div>
      <div className="mt-2.5 flex items-center gap-3">
        <span className="rounded-full bg-accent px-3 py-1 text-[11px] font-semibold text-accent-contrast">
          Open
        </span>
        <span className="text-[11px] font-semibold text-accent-text">More</span>
        <span className="ml-auto inline-flex h-4 w-7 items-center rounded-full bg-accent px-0.5">
          <span className="ml-auto size-3 rounded-full bg-accent-knob" />
        </span>
      </div>
    </div>
  );
}

export function AppearancePreview({
  theme,
  accent,
}: {
  theme: 'system' | Theme;
  /** The accent's base colour, as `accentHex` gives it. */
  accent: string;
}) {
  const system: Theme = window.matchMedia?.('(prefers-color-scheme: light)').matches
    ? 'light'
    : 'dark';
  const shown = theme === 'system' ? system : theme;
  return (
    <PreviewStage
      label={`Beekeeper in the ${shown} theme`}
      caption={theme === 'system' ? 'Follows Windows.' : undefined}
    >
      <div aria-hidden className="flex gap-3 p-4">
        <Look theme="light" chosen={shown === 'light'} accent={accent} />
        <Look theme="dark" chosen={shown === 'dark'} accent={accent} />
      </div>
    </PreviewStage>
  );
}
