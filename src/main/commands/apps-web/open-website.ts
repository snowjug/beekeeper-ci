import { BROWSER_TITLES } from '@shared/browsers';
import { failureForLog } from '@shared/failure';
import type { NormalizedInput } from '@shared/assistant/normalize';
import { matchLeadingVerb } from '../text';
import { defineCommand, type CommandMatch } from '../types';
import {
  openedInBrowser,
  openIn,
  resolveBrowser,
  spokenWhere,
  type BrowserAsked,
} from './browsers';
import { browserFailure, mineRefused, OPEN_BROWSER, statusCard } from './cards';
import { DESCRIPTOR, parseWebsite, restoreCase } from './domain';
import { findKnownSite } from './sites';

export interface OpenWebsiteSlots {
  url: string;
  host: string;
  /** The browser that was named; none: the default one. */
  browser?: BrowserAsked;
}

const WEB_VERBS = [
  'open',
  'go to',
  'visit',
  'navigate to',
  'browse to',
  'browse',
  'take me to',
  'head to',
  'load',
  'launch',
  'show me',
];
/** "go to youtube" names a well-known site as "open youtube" does; "go to sleep" names none. */
const GOING: ReadonlySet<string> = new Set([
  'go to',
  'visit',
  'navigate to',
  'browse to',
  'take me to',
  'head to',
]);
const BROWSER_FIRST = new RegExp(`^${OPEN_BROWSER}`);

/** "open youtube in brave": a site by its name, or an address, in the browser that was named. */
function matchInBrowser(input: NormalizedInput): CommandMatch<OpenWebsiteSlots> | null {
  const asked = openedInBrowser(input.text, BROWSER_FIRST);
  if (asked === null) return null;
  const target = asked.target.replace(DESCRIPTOR, '');
  const site = findKnownSite(target);
  const website =
    site !== null
      ? { url: site.url, host: new URL(site.url).hostname }
      : parseWebsite(restoreCase(input.raw, target));
  if (website === null) return null;
  const browser = asked.browser === null ? {} : { browser: asked.browser };
  // Above opening an app of that name (0.93): a browser was named.
  return { slots: { ...website, ...browser }, score: asked.exact ? 0.96 : 0.85 };
}

export const openWebsiteCommand = defineCommand<OpenWebsiteSlots>({
  id: 'open-website',
  number: 5,
  group: 'apps-web',
  title: 'Open a website',
  icon: 'web',
  sendsWords: true,
  examples: [
    'Open github.com',
    'Go to example.org',
    'Visit https://news.ycombinator.com',
    'Open the website bbc.co.uk',
    'Navigate to openai.com/research',
  ],

  match(input) {
    const inBrowser = matchInBrowser(input);
    if (inBrowser !== null) return inBrowser;
    const verb = matchLeadingVerb(input.text, WEB_VERBS);
    if (verb !== null && GOING.has(verb.verb)) {
      const site = findKnownSite(verb.rest);
      if (site !== null) {
        const slots = { url: site.url, host: new URL(site.url).hostname };
        return { slots, score: verb.exact ? 0.94 : 0.85 };
      }
    }
    // A lone address ("github.com") is opened too, but with less certainty.
    const token = verb === null ? input.text : verb.rest.replace(DESCRIPTOR, '');
    if (token.includes(' ')) return null;

    // Paths and queries are case-sensitive: take the address from the original text.
    const website = parseWebsite(restoreCase(input.raw, token));
    if (website === null) return null;
    const explicitScheme = /^https?:\/\//.test(token);
    let score = verb === null ? (explicitScheme ? 0.9 : 0.72) : explicitScheme ? 0.98 : 0.96;
    if (verb !== null && !verb.exact) score = 0.85;
    return { slots: { url: website.url, host: website.host }, score };
  },

  async run({ url, host, browser: asked }, ctx) {
    const refused = mineRefused(asked, ctx, (name) => `open ${url} in ${name}`);
    if (refused !== null) return refused;
    const browser = resolveBrowser(asked, ctx);
    let opened = false;
    try {
      opened = await openIn(ctx.services.ui, url, browser, ctx.signal);
    } catch (error) {
      ctx.logger.warn('Could not open a web address:', failureForLog(error));
    }
    if (!opened) return browserFailure(ctx, browser, asked);
    const where = browser === undefined ? '' : ` in ${BROWSER_TITLES[browser]}`;
    const card = statusCard(ctx, {
      tone: 'success',
      icon: 'web',
      title: `Opening ${host}${where}`,
      detail: url,
      copyText: url,
      openUrl: url,
      ...(browser === undefined ? {} : { openIn: browser }),
    });
    return {
      cards: [card],
      speech: `Opening ${host}${spokenWhere(asked, browser)}.`,
      autoCloseMs: 1500,
    };
  },
});
