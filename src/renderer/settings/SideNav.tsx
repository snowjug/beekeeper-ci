import { motion } from 'framer-motion';
import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import { Icon } from '@renderer/components/Icon';
import { spring } from '@renderer/motion/tokens';
import { nextTabIndex, PANEL_ID, shownSections, tabId, type SettingsPage } from './lib/nav';

export interface SideNavProps {
  section: SettingsPage;
  /** The system, from app:info: the pages of one system alone are listed once it is known. */
  platform?: string;
  onSelect: (section: SettingsPage) => void;
}

/**
 * Vertical tab list with roving tabindex: Tab enters it once, arrow keys / Home / End move the
 * focus and Enter or Space activate the focused section. The active indicator glides between items.
 */
export function SideNav({ section, platform, onSelect }: SideNavProps) {
  const sections = shownSections(platform);
  const current = Math.max(
    0,
    sections.findIndex((entry) => entry.id === section),
  );
  const [focusIndex, setFocusIndex] = useState(current);
  const tabs = useRef<Array<HTMLButtonElement | null>>([]);

  useEffect(() => {
    setFocusIndex(current);
    // A page opened from elsewhere keeps its rail item in view.
    tabs.current[current]?.scrollIntoView?.({ block: 'nearest' });
  }, [current]);

  const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>, index: number): void => {
    const next = nextTabIndex(index, event.key, sections.length);
    if (next === null) return;
    event.preventDefault();
    setFocusIndex(next);
    tabs.current[next]?.focus();
  };

  return (
    <div
      role="tablist"
      aria-orientation="vertical"
      aria-label="Settings sections"
      className="bk-rail flex w-[216px] shrink-0 flex-col gap-px overflow-y-auto px-2.5 py-2 [scrollbar-width:thin]"
    >
      {sections.map((item, index) => {
        const selected = item.id === section;
        return (
          <button
            key={item.id}
            ref={(node) => {
              tabs.current[index] = node;
            }}
            id={tabId(item.id)}
            type="button"
            role="tab"
            aria-selected={selected}
            aria-controls={PANEL_ID}
            tabIndex={index === focusIndex ? 0 : -1}
            onClick={() => onSelect(item.id)}
            onFocus={() => setFocusIndex(index)}
            onKeyDown={(event) => onKeyDown(event, index)}
            className="relative flex h-8 shrink-0 items-center gap-3 rounded-[10px] px-3 text-left text-[13.5px] transition-colors duration-[var(--bk-dur-fast)] hover:bg-raised"
          >
            {selected ? (
              <motion.span
                aria-hidden
                layoutId="settings-nav-indicator"
                transition={spring.snappy}
                className="absolute inset-0 rounded-[10px] bg-accent/16"
              />
            ) : null}
            <span className={`relative ${selected ? 'text-accent-text' : 'text-fg-muted'}`}>
              <Icon name={item.icon} size={17} />
            </span>
            <span
              className={`relative ${selected ? 'font-semibold text-fg' : 'font-medium text-fg-muted'}`}
            >
              {item.label}
            </span>
          </button>
        );
      })}
    </div>
  );
}
