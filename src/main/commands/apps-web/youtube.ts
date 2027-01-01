import type { SearchCard } from '@shared/cards';
import { failureForLog } from '@shared/failure';
import { defineCommand } from '../types';
import {
  browserNamed,
  openIn,
  resolveBrowser,
  searchBrowser,
  spokenWhere,
  youtubeInBrowser,
  type BrowserAsked,
} from './browsers';
import { browserFailure, goesOn, mineRefused, OPEN_BROWSER, spoken, tidyQuery } from './cards';

export interface YouTubeSlots {
  query: string;
  /** The browser that was named; none: the default one. */
  browser?: BrowserAsked;
}

const SEARCH_URL = 'https://www.youtube.com/results?search_query=';
const SITE = '(?:on|in|from|via|using|at)\\s+youtube';

/** Every phrase that names YouTube explicitly; the capture group is the search text. */
const PATTERNS: readonly RegExp[] = [
  // "play despacito on youtube", "play some jazz on youtube", "watch cat videos on youtube"
  new RegExp(`^(?:play|watch|put on|stream|show me|show)\\s+(.+?)\\s+${SITE}$`),
  // "search for cats on youtube", "look up lofi on youtube", "find speedruns on youtube"
  new RegExp(`^(?:search|find|look\\s?up)\\s+(?:for\\s+)?(.+?)\\s+${SITE}$`),
  // "search youtube for cats", "search on youtube for cats", "find on youtube cats"
  /^(?:search|find|look\s?up)\s+(?:on\s+|in\s+)?youtube(?:\s+for)?\s+(.+)$/,
  // "youtube lofi beats", "youtube search cats", "youtube for cats"
  /^youtube\s+(?:search\s+)?(?:for\s+)?(.+)$/,
];
/** "open youtube and search for cats", "go to youtube and play despacito". */
const OPEN_THEN =
  /^(?:open|go\s+to|launch|take\s+me\s+to)\s+you\s?tube\s+(?:and\s+(?:then\s+)?|then\s+)?(?:search|look\s?up|find|play|watch|put\s+on)\s+(?:(?:for|up)\s+)?(.+)$/;
/** "open chrome and search cats on youtube": the browser is only where YouTube is searched. */
const BROWSER_PREFIX = new RegExp(`^${OPEN_BROWSER}`);
const FILLER = /^(?:some|a|an|the|any)\s+/;

export const youtubeCommand = defineCommand<YouTubeSlots>({
  id: 'youtube',
  number: 4,
  group: 'apps-web',
  title: 'Play on YouTube',
  icon: 'youtube',
  sendsWords: true,
  examples: [
    'Play despacito on YouTube',
    'YouTube lofi beats',
    'Play some jazz on YouTube',
    'Search YouTube for cats',
    'Watch speedruns on YouTube',
  ],

  match(input) {
    let text = input.text;
    let browser: BrowserAsked = null;
    for (const split of [youtubeInBrowser, searchBrowser]) {
      const found = split(text);
      if (found !== null) [text, browser] = [found.rest, found.browser ?? browser];
    }
    const prefix = BROWSER_PREFIX.exec(text);
    if (prefix !== null) {
      text = text.slice(prefix[0].length);
      browser ??= browserNamed(prefix[1] ?? '');
    }
    const opened = OPEN_THEN.exec(text)?.[1];
    // Another step after what was opened or searched in a browser is not only a search.
    if (goesOn(opened ?? (prefix === null ? '' : text))) return null;
    for (const pattern of [OPEN_THEN, ...PATTERNS]) {
      const found = pattern.exec(text)?.[1];
      if (found === undefined) continue;
      // "play despacito in brave on youtube"
      const inside = searchBrowser(found);
      const query = tidyQuery((inside?.rest ?? found).replace(FILLER, ''));
      if (query === '') continue;
      browser ??= inside?.browser ?? null;
      return { slots: { query, ...(browser === null ? {} : { browser }) }, score: 0.95 };
    }
    return null;
  },

  async run({ query, browser: asked }, ctx) {
    const url = `${SEARCH_URL}${encodeURIComponent(query)}`;
    const refused = mineRefused(asked, ctx, (name) => `play ${query} on youtube in ${name}`);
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
      engine: 'youtube',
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
      speech: `Searching YouTube for ${spoken(query)}${spokenWhere(asked, browser)}.`,
      autoCloseMs: 3000,
    };
  },
});
