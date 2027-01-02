import { motion, useMotionValue, useTransform } from 'framer-motion';
import { useContext, useEffect, type ReactNode } from 'react';
import { sectionMeta, type SettingsPage } from '../lib/nav';
import { PageScroll } from './PageStack';

export interface SectionPageProps {
  section: SettingsPage;
  /** A live preview of what the page changes, above its groups. */
  preview?: ReactNode;
  children: ReactNode;
}

/**
 * A page of Settings as iOS draws it: a large title that shrinks away as the page scrolls, and a small one in a bar that
 * comes in its place. The preview, where there is one, comes first.
 */
export function SectionPage({ section, preview, children }: SectionPageProps) {
  const meta = sectionMeta(section);
  const scroller = useContext(PageScroll);
  const scrolled = useMotionValue(0);
  const scale = useTransform(scrolled, [0, 56], [1, 0.82]);
  const fading = useTransform(scrolled, [12, 52], [1, 0]);
  const bar = useTransform(scrolled, [32, 60], [0, 1]);

  useEffect(() => {
    const element = scroller?.current;
    if (!element) return;
    const follow = () => scrolled.set(element.scrollTop);
    element.addEventListener('scroll', follow, { passive: true });
    follow();
    return () => element.removeEventListener('scroll', follow);
  }, [scroller, scrolled]);

  // The dashboard is a grid of cards and takes the room that there is; the other pages are read down a column.
  const width = section === 'dashboard' ? 'max-w-[1200px]' : 'max-w-[720px]';
  return (
    <div className="pb-10">
      <motion.div
        aria-hidden
        style={{ opacity: bar }}
        className="bk-page-bar pointer-events-none sticky top-0 z-10 -mb-11 flex h-11 items-center justify-center text-[14px] font-semibold text-fg"
      >
        {meta.title}
      </motion.div>
      <div className={`mx-auto flex w-full ${width} flex-col gap-5 px-6 pt-3`}>
        <header className="px-1">
          <motion.h1
            style={{ scale, opacity: fading }}
            className="origin-left font-display text-[28px] leading-9 font-bold tracking-tight text-fg"
          >
            {meta.title}
          </motion.h1>
        </header>
        {preview}
        {children}
      </div>
    </div>
  );
}
