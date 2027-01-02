import type { ReactNode } from 'react';

/**
 * A live preview at the top of a page: a glass sheet around a stage, on which the real thing is drawn as the settings
 * now make it. The stage is a wallpaper of the brand, so that glass reads as glass.
 */
export function PreviewStage({
  label,
  caption,
  below,
  children,
  className = '',
}: {
  /** What the preview shows, for a screen reader. */
  label: string;
  caption?: ReactNode;
  /** Controls that try it out, in the sheet under the stage. */
  below?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <figure role="figure" aria-label={label} className="bk-preview rounded-[22px] p-2">
      <div className={`bk-stage relative overflow-hidden rounded-[16px] ${className}`}>
        {children}
      </div>
      {below}
      {caption ? (
        <figcaption className="px-2 pt-2 pb-0.5 text-[12px] text-fg-muted">{caption}</figcaption>
      ) : null}
    </figure>
  );
}
