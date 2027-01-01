import type { SearchCard } from '@shared/cards';
import { failureForLog } from '@shared/failure';
import { matchLeadingVerb } from '../text';
import { defineCommand } from '../types';
import {
  browserNamed,
  openedInBrowser,
  openIn,
  resolveBrowser,
  searchBrowser,
  spokenWhere,
  type BrowserAsked,
} from './browsers';
import { browserFailure, goesOn, mineRefused, OPEN_BROWSER, spoken, tidyQuery } from './cards';
import { DESCRIPTOR, parseWebsite } from './domain';
import { findKnownSite } from './sites';

export type SearchEngine = 'google' | 'bing';

export interface WebSearchSlots {
  engine: SearchEngine;
  query: string;
  /** The browser that was named; none: the default one. */
  browser?: BrowserAsked;
}

const ENGINES: Readonly<Record<SearchEngine, { label: string; url: string }>> = {
  google: { label: 'Google', url: 'https://www.google.com/search?q=' },
  bing: { label: 'Bing', url: 'https://www.bing.com/search?q=' },
};
const DEFAULT_ENGINE: SearchEngine = 'bing';
/** The longest name that "open … in chrome" searches for. */
const MAX_OPENED_WORDS = 6;

/** "google best pizza", "bing weather paris", "google search for cats". */
const ENGINE_FIRST = /^(google|bing)\s+(?:search\s+)?(?:for\s+|about\s+)?(.+)$/;
const OPEN_BROWSER_AT_START = new RegExp(`^${OPEN_BROWSER}`);
/** "open google and search for cats", "open chrome and search cats": the search is made in the browser, when one is named. */
const BROWSER_THEN = new RegExp(`^${OPEN_BROWSER}(search|look\\s?up|find|google)\\s+(.+)$`);
/** "search on chrome for cats": the browser is where the search is made. */
const LEADING_BROWSER =
  /^(?:in|on|using|with)\s+(?:(?:the|my)\s+)?((?:google\s+)?chrome|(?:microsoft\s+)?edge|firefox|brave)(?:\s+browser)?\s+for\s+(.+)$/;
/** "search for cats", "look up electron docs", "search the web for x", "find x on google". */
const VERB_FIRST =
  /^(?:(?:do|run|perform)\s+a\s+)?(?:(?:web|internet|online)\s+)?(search|look\s?up|find)\s+(.+)$/;
const LEADING_ENGINE =
  /^(?:(?:on|in|using|with|via|through)\s+)?(?:the\s+)?(web|internet|net|online|google|bing|youtube)(?:\s+(?:for|about))?\s+(.+)$/;
const ONLY_AN_ENGINE = /^(?:the\s+)?(?:web|internet|net|online|google|bing)$/;
const TRAILING_ENGINE =
  /^(.+?)\s+(?:(?:on|in|using|with|via|through)\s+(?:the\s+)?(web|internet|net|google|bing|youtube)|online)$/;
/** Searching these is a job for other commands (notes, screen search, definitions). */
const NOT_A_WEB_QUERY =
  /^(?:for|about|up|the|a|an|me|something|anything|this|that|it|these|those|the screen|my screen|screen|the image|this image|what'?s on (?:my )?screen)$|^(?:(?:my|the)\s+)?(?:notes?|reminders?|timers?|alarms?|history)(?:\s|$)/;
const DEFINITION_QUERY = /^(?:the\s+)?(?:meaning|definitions?)\s+of\b/;

interface ParsedSearch {
  engine: SearchEngine;
  /** The words say where to search. */
  named: boolean;
  query: string;
  score: number;
  browser?: BrowserAsked;
}

function asEngine(word: string | undefined): SearchEngine | null {
  return word === 'google' || word === 'bing' ? word : null;
}

function parseSearch(text: string): ParsedSearch | null {
  const then = BROWSER_THEN.exec(text);
  if (then !== null) {
    const [, browser = '', verb = '', rest = ''] = then;
    if (goesOn(rest)) return null;
    // What follows is read as a search of its own, its destination too; the browser says where only when it does not.
    const inner = parseSearch(`${verb === 'google' ? 'google' : 'search'} ${rest}`);
    if (inner === null) return null;
    const engine =
      inner.named || /^(?:(?:the|my)\s+)?browser$/.test(browser)
        ? inner.engine
        : /bing|edge/.test(browser)
          ? 'bing'
          : 'google';
    return { ...inner, engine, browser: browserNamed(browser) ?? inner.browser, score: 0.95 };
  }

  const first = ENGINE_FIRST.exec(text);
  if (first !== null) {
    return finish(asEngine(first[1]), first[2] ?? '', 0.95);
  }

  const verbMatch = VERB_FIRST.exec(text);
  if (verbMatch === null) return null;
  const verb = verbMatch[1] ?? '';
  let rest = verbMatch[2] ?? '';
  let engine: SearchEngine | null = null;
  let explicit = false;

  // "search on chrome for cats"
  const [, where = '', after = ''] = LEADING_BROWSER.exec(rest) ?? [];
  const browser = browserNamed(where);
  if (browser !== null) {
    explicit = true;
    rest = after;
  }

  const leading = LEADING_ENGINE.exec(rest);
  if (leading !== null) {
    if (leading[1] === 'youtube') return null;
    engine = asEngine(leading[1]);
    explicit = true;
    rest = leading[2] ?? '';
  } else if (ONLY_AN_ENGINE.test(rest)) {
    return null;
  }

  const trailing = TRAILING_ENGINE.exec(rest);
  if (trailing !== null) {
    if (trailing[2] === 'youtube') return null;
    engine ??= asEngine(trailing[2]);
    explicit = true;
    rest = trailing[1] ?? '';
  }

  if (verb === 'find' && !explicit) return null;
  const score = explicit ? 0.95 : verb === 'search' ? 0.9 : 0.85;
  const search = finish(engine, rest.replace(/^(?:for|about|up)\s+/, ''), score);
  return search === null || browser === null ? search : { ...search, browser };
}

function finish(engine: SearchEngine | null, rawQuery: string, score: number): ParsedSearch | null {
  const query = tidyQuery(rawQuery);
  if (query === '' || NOT_A_WEB_QUERY.test(query)) return null;
  return {
    engine: engine ?? DEFAULT_ENGINE,
    named: engine !== null,
    query,
    // Another command (define) is the better home for "look up the meaning of ...".
    score: DEFINITION_QUERY.test(query) ? Math.min(score, 0.55) : score,
  };
}

export const webSearchCommand = defineCommand<WebSearchSlots>({
  id: 'web-search',
  number: 3,
  group: 'apps-web',
  title: 'Search the web',
  icon: 'search',
  sendsWords: true,
  examples: [
    'Search for cats',
    'Google best pizza',
    'Bing weather in Paris',
    'Search the web for rust tutorials',
    'Look up Electron docs',
    'Search Bing for TypeScript generics',
  ],

  match(input) {
    const unknown = openedUnknown(input.text);
    if (unknown !== null) return unknown;
    const split = searchBrowser(input.text);
    const text = split?.rest ?? input.text;
    let parsed = parseSearch(text);
    if (parsed === null) {
      // "serach for cats": forgive a typo in the verb, with less confidence.
      const fixed = matchLeadingVerb(text, ['search']);
      const retry =
        fixed !== null && !fixed.exact ? parseSearch(`search ${fixed.rest}`.trim()) : null;
      if (retry !== null) parsed = { ...retry, score: Math.min(retry.score, 0.8) };
    }
    if (parsed === null) return null;
    const { engine, query, score } = parsed;
    const browser = split?.browser ?? parsed.browser;
    return { slots: { engine, query, ...(browser == null ? {} : { browser }) }, score };
  },

  async run({ engine, query, browser: asked }, ctx) {
    const { label, url: base } = ENGINES[engine];
    const url = `${base}${encodeURIComponent(query)}`;
    const refused = mineRefused(asked, ctx, (name) => `search ${engine} for ${query} in ${name}`);
    if (refused !== null) return refused;
    const browser = resolveBrowser(asked, ctx);
    let opened = false;
    try {
      opened = await openIn(ctx.services.ui, url, browser, ctx.signal);
    } catch (error) {
      ctx.logger.warn('Could not open a web search:', failureForLog(error));
    }

    const card: SearchCard = {
      kind: 'search',
      id: ctx.newId(),
      createdAt: ctx.now.getTime(),
      engine,
      query,
      url,
      openUrl: url,
      ...(browser === undefined || !opened ? {} : { openIn: browser }),
      copyText: query,
    };
    if (!opened) {
      const failure = browserFailure(ctx, browser, asked);
      return { cards: [card, ...failure.cards], speech: failure.speech, failed: true };
    }
    return {
      cards: [card],
      speech: `Searching ${label} for ${spoken(query)}${spokenWhere(asked, browser)}.`,
      autoCloseMs: 3000,
    };
  },
});

/** Things of a browser, words that name nothing, the user's own things and files (".gitignore", "report.सारांश"): "open … in chrome" searches for none of them. */
const NOTHING_TO_SEARCH =
  /\b(?:tabs?|windows?|incognito|private|settings|downloads|history|bookmarks|extensions)\b|^(?:my|our)\b|^(?:it|that|this|them|something|anything|the\s+(?:app|page|link)|app|page|link)$|^(?:the\s+)?(?:file|folder)\b|\bfiles?$|\\|\.[^\s.]+(?=\s|$)/;
/** The quotes around words ("my statement.pdf" names a file too), apostrophes inside them aside. */
const QUOTES = /["“”]|(?<![a-z0-9])['‘’]|['‘’](?![a-z0-9])/g;

/** "open amazon prime in brave": a thing that is no site by its name and no address is searched for in that browser. */
function openedUnknown(text: string) {
  const asked = openedInBrowser(text, OPEN_BROWSER_AT_START);
  if (asked === null || asked.browser === null || !asked.exact) return null;
  const target = tidyQuery(asked.target.replace(DESCRIPTOR, ''));
  if (target === '' || target.split(' ').length > MAX_OPENED_WORDS || goesOn(target)) return null;
  const bare = tidyQuery(target.replace(QUOTES, ' '));
  if (NOTHING_TO_SEARCH.test(bare) || findKnownSite(target) !== null) return null;
  if (!target.includes(' ') && parseWebsite(target) !== null) return null;
  const slots: WebSearchSlots = { engine: DEFAULT_ENGINE, query: target, browser: asked.browser };
  // Above opening an app of that name (0.93): a browser was named.
  return { slots, score: 0.94 };
}
