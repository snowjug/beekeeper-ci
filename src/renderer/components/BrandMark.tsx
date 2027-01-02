import smallMark from '../../../assets/brand/beekeeper-mark-small.svg';
import icon256 from '../../../assets/icons/icon-256.png';

export interface BrandMarkProps {
  size?: number;
  /** Accessible name; the mark is decorative when omitted. */
  title?: string;
}

/**
 * The logo, from the same sources as the shortcuts and the installer (scripts/gen-icons.mjs): up to
 * 32 px the small mark, a vector that stays sharp at any display scale, and the full mark above.
 */
export function BrandMark({ size = 24, title }: BrandMarkProps) {
  return (
    <img
      src={size <= 32 ? smallMark : icon256}
      width={size}
      height={size}
      alt={title ?? ''}
      draggable={false}
    />
  );
}
