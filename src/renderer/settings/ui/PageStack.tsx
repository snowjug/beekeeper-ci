/**
 * Pages pushed and popped as on iOS: going down the rail, the new page slides in from the right while the old one moves
 * 30% left and dims; going up, the other way. Only transforms and opacity move, a new choice turns a move around where it
 * is, and with reduced motion the pages only fade.
 */
import {
  AnimatePresence,
  motion,
  useIsPresent,
  useReducedMotionConfig,
  type Transition,
  type Variants,
} from 'framer-motion';
import { createContext, useEffect, useRef, useState, type ReactNode, type RefObject } from 'react';
import { tween } from '@renderer/motion/tokens';

/** The scroller of the page that a component is on, for the title that shrinks as it scrolls. */
export const PageScroll = createContext<RefObject<HTMLDivElement> | null>(null);

const SLIDE: Transition = { type: 'spring', stiffness: 420, damping: 42, mass: 1 };

const push: Variants = {
  enter: (forward: boolean) => ({
    x: forward ? '100%' : '-30%',
    opacity: forward ? 1 : 0.4,
    zIndex: forward ? 2 : 1,
  }),
  center: { x: '0%', opacity: 1, zIndex: 2 },
  leave: (forward: boolean) => ({
    x: forward ? '-30%' : '100%',
    opacity: forward ? 0.4 : 1,
    zIndex: forward ? 1 : 3,
  }),
};

const fade: Variants = {
  enter: { opacity: 0 },
  center: { opacity: 1 },
  leave: { opacity: 0 },
};

function Page({
  forward,
  variants,
  transition,
  children,
}: {
  forward: boolean;
  variants: Variants;
  transition: Transition;
  children: ReactNode;
}) {
  const present = useIsPresent();
  const scroller = useRef<HTMLDivElement>(null);

  // The page on its way out is neither read nor pressed.
  useEffect(() => {
    scroller.current?.toggleAttribute('inert', !present);
  }, [present]);

  return (
    <motion.div
      ref={scroller}
      custom={forward}
      variants={variants}
      initial="enter"
      animate="center"
      exit="leave"
      transition={transition}
      aria-hidden={present ? undefined : true}
      className="absolute inset-0 overflow-y-auto bg-surface-solid"
    >
      <PageScroll.Provider value={scroller}>{children}</PageScroll.Provider>
    </motion.div>
  );
}

export function PageStack({
  page,
  position,
  children,
}: {
  /** What page this is: a new value moves. */
  page: string;
  /** Where the page stands in the rail: a later one is pushed, an earlier one comes back. */
  position: number;
  children: ReactNode;
}) {
  const reduced = useReducedMotionConfig();
  const [last, setLast] = useState({ position, forward: true });
  // Adjusted while rendering, so that the leaving page already knows which way it goes.
  if (last.position !== position) setLast({ position, forward: position > last.position });
  const { forward } = last;

  return (
    <div className="relative min-w-0 flex-1 overflow-hidden">
      <AnimatePresence initial={false} custom={forward}>
        <Page
          key={page}
          forward={forward}
          variants={reduced ? fade : push}
          transition={reduced ? tween.base : SLIDE}
        >
          {children}
        </Page>
      </AnimatePresence>
    </div>
  );
}
