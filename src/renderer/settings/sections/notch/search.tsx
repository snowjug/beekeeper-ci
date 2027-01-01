/**
 * The search of the Notch page, as LiquidNotch's settings have it: Ctrl+F or just type; every word must be found,
 * whatever its case or accents, in a row's words; the rows found stay live. Esc clears it, then closes the window.
 */
import {
  Children,
  createContext,
  useContext,
  useEffect,
  useRef,
  type ReactElement,
  type ReactNode,
} from 'react';
import { Icon } from '@renderer/components/Icon';
import { SettingsGroup } from '@renderer/components/forms';
import { useController } from '../../context';

export const Search = createContext('');

const plain = (text: string): string =>
  text.normalize('NFD').replace(/\p{M}/gu, '').toLocaleLowerCase('en');

/** Whether every word of `query` is in `text`; all is found by none. */
export function finds(query: string, text: string): boolean {
  const found = plain(text);
  return plain(query)
    .split(/\s+/)
    .every((word) => found.includes(word));
}

/** What a row of the page is found by: its label, its description and `find`, for what those do not say. */
interface RowWords {
  label?: string;
  description?: ReactNode;
  find?: string;
}

/** A group of the page with the rows that the search finds; one with none is left out. */
export function Group({ title, children }: { title: string; children: ReactNode }) {
  const query = useContext(Search);
  const rows = Children.toArray(children).filter((row) => {
    const { label, description, find } = (row as ReactElement<RowWords>).props;
    const words = [title, label, typeof description === 'string' ? description : '', find];
    return finds(query, words.join(' '));
  });
  return rows.length === 0 ? null : <SettingsGroup title={title}>{rows}</SettingsGroup>;
}

/** Whether a key typed there is meant for it. */
function takesText(target: EventTarget | null): boolean {
  return (
    target instanceof Element &&
    target.closest('input:not([type="range"]), textarea, select, [contenteditable="true"]') !== null
  );
}

export function SearchBox({ query, onQuery }: { query: string; onQuery: (query: string) => void }) {
  const controller = useController();
  const box = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const onKey = (event: KeyboardEvent): void => {
      const input = box.current;
      if (!input || event.defaultPrevented || event.isComposing || event.altKey || event.metaKey) {
        return;
      }
      if (event.key === 'Escape') {
        if (query !== '') {
          event.preventDefault();
          onQuery('');
        } else if (event.target === input || !takesText(event.target)) {
          void controller.run('Could not close the window', (bridge) =>
            bridge.invoke('window:closeSelf'),
          );
        }
        return;
      }
      if (event.ctrlKey && event.key.toLowerCase() === 'f') {
        event.preventDefault();
        input.focus();
        input.select();
      } else if (
        !event.ctrlKey &&
        event.key.length === 1 &&
        event.key !== ' ' &&
        !takesText(event.target)
      ) {
        // The letter goes on into the box that takes the keys now.
        input.focus();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [controller, query, onQuery]);

  return (
    <div className="relative">
      <span className="pointer-events-none absolute inset-y-0 left-3 flex items-center text-fg-muted">
        <Icon name="search" size={16} />
      </span>
      <input
        ref={box}
        type="search"
        value={query}
        aria-label="Search the notch’s settings"
        placeholder="Search (Ctrl+F, or just type)"
        spellCheck={false}
        autoComplete="off"
        onChange={(event) => onQuery(event.target.value)}
        className="h-9 w-full rounded-control border border-line bg-sunken pr-3 pl-9 text-[14px] text-fg placeholder:text-fg-faint"
      />
    </div>
  );
}
