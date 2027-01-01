/**
 * "Open youtube in brave", "open brave and go to youtube": the browser that a page or a search is asked for in. A question about
 * a browser ("how to clear cache in chrome") keeps its words.
 */
import { BROWSER_TITLES, type BrowserId } from '@shared/browsers';
import { matchLeadingVerb } from '../text';
import type { RunContext, UiBridge } from '../types';

/** Each browser's names, as they are typed or heard. */
const NAMES = String.raw`google\s+chrome|chrome|microsoft\s+edge|edge|mozilla\s+firefox|firefox|fire\s+fox|brave`;
const PREPOSITION = String.raw`(?:in|on|using|with|via|through|inside)`;
const SUFFIX = new RegExp(
  String.raw`^(.*?\S)\s+${PREPOSITION}\s+(?:(the|my|a)\s+)?(?:(${NAMES})(\s+browser)?|(browser))$`,
);
/** "in" heard as "and": "open youtube and brave browser". The site opened in that browser does both. */
const AND_BROWSER = new RegExp(String.raw`^(.*?\S)\s+and\s+(?:the\s+)?(${NAMES})\s+browser$`);
const YOUTUBE_THEN = new RegExp(
  String.raw`^((?:open|go\s+to|launch|take\s+me\s+to)\s+you\s?tube)\s+${PREPOSITION}\s+(?:(?:the|my)\s+)?(${NAMES})(?:\s+browser)?(?=\s+(?:and|then)\s)`,
);
/** "on edge" as a state of mind, not a browser: "why am i on edge". */
const ON_EDGE =
  /\b(?:feel(?:s|ing)?|felt|am|i'm|is|are|was|be|being|get(?:ting)?|so|very|bit|me|us)\s+on\s+edge$/;
/** Words that are food, programming and music too: a browser's only with something done to them ("clear cache"). */
const ALSO_OTHER = String.raw`(?:cache|cookies|javascript|tabs?)`;
const DONE_TO_THEM = String.raw`(?:clear(?:ing)?|delet(?:e|ing)|enabl(?:e|ing)|disabl(?:e|ing)|block(?:ing)?|allow(?:ing)?|turn(?:ing)?\s+(?:on|off)|manag(?:e|ing)|view(?:ing)?|see|reset(?:ting)?|remov(?:e|ing)|restor(?:e|ing)|reopen(?:ing)?|stored)`;
/** What is done to tabs, cookies or JavaScript only in a browser ("pin tabs", "export cookies", "inspect javascript"), and how many tabs one takes. */
const BROWSER_DEEDS = String.raw`(?:un)?pin(?:n(?:ed|ing))?\b.*\btabs?|tabs?\b.*\b(?:un)?pinn(?:ed|ing)|(?:(?:un)?mut(?:e|ed|ing)|(?:group|sync)(?:ed|ing)?)\b.*\btabs?|(?:ex|im)port(?:ed|ing)?\b.*\b(?:cookies|tabs?)|(?:inspect|debug)(?:g?ing)?\b.*\bjavascript|(?:max(?:imum)?|number|limit)\s+(?:(?:number|limit)\s+)?(?:(?:of|on)\s+)?(?:open\s+)?tabs?|tabs?\s+limit|too\s+many\s+(?:open\s+)?tabs?`;
/**
 * What a browser does or has, which makes it the topic of a search and not where it is made ("how to clear cache in chrome"); hair and file extensions are
 * no browser's.
 */
const BROWSER_HELP = new RegExp(
  String.raw`\b(?:(?:browsing|search)\s+history|(?:clear(?:ing)?|delet(?:e|ing))\s+(?:(?:the|my)\s+)?history|(?<!\b(?:hair|lash|eyelash|nail|file|tape[\s-]in|clip[\s-]in)\s)extensions?|add-?ons?|bookmarks?|incognito|private\s+(?:window|mode|browsing)|pop-?ups?|passwords?|default\s+(?:search|browser)|home\s?page|notifications?|settings|(?:new|closed)\s+tabs?|autofill|dev(?:eloper)?\s?tools|view\s+source|keeps?\s+crashing|not\s+(?:working|loading|opening)|${BROWSER_DEEDS}|${DONE_TO_THEM}\b.*\b${ALSO_OTHER}|${ALSO_OTHER}\b.*\b${DONE_TO_THEM})\b`,
);
/** A place that is searched, after which a browser is where it is searched ("… on youtube in chrome"). */
const AT_A_SITE = /\s(?:on|in)\s+(?:the\s+)?(?:you\s?tube|google|bing|web|internet)$/;

export const BROWSER_VERBS = [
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
  'start',
  'show me',
  'pull up',
  'bring up',
];
/** "open brave and go to …", after `OPEN_BROWSER`. */
const THEN_GO = /^(?:go\s+to|open|visit|navigate\s+to)\s+(.+)$/;

/** A browser that is named, or the user's own ("my browser"), or none in particular ("the browser"). */
export type BrowserAsked = BrowserId | 'mine' | null;

export function browserNamed(name: string): BrowserAsked {
  if (name.includes('chrome')) return 'chrome';
  if (/^(?:microsoft\s+)?edge/.test(name)) return 'edge';
  if (/fire\s?fox/.test(name)) return 'firefox';
  if (name.startsWith('brave')) return 'brave';
  return /^my\s+browser$/.test(name) ? 'mine' : null;
}

export interface InBrowser {
  /** The words without the browser. */
  rest: string;
  browser: BrowserAsked;
  /** The words say "browser": it is where, whatever the words are about. */
  explicit?: boolean;
}

/** The browser that the words end with: "open youtube in brave browser". */
export function splitBrowser(text: string): InBrowser | null {
  const found = SUFFIX.exec(text);
  if (found === null) return null;
  const [, rest = '', article, name, browserWord, bare] = found;
  if (bare !== undefined)
    return { rest, browser: article === 'my' ? 'mine' : null, explicit: true };
  // "on the edge", "with the brave": words of their own, unless they say "browser" or "my".
  const idiom =
    browserWord === undefined &&
    (((article === 'the' || article === 'a') && (name === 'edge' || name === 'brave')) ||
      ON_EDGE.test(text));
  if (idiom) return null;
  // "using brave" and "via brave" say where, whatever the words are about.
  const where = /^\s*(?:using|via)\s/.test(text.slice(rest.length));
  return { rest, browser: browserNamed(name ?? ''), explicit: browserWord !== undefined || where };
}

/** The browser that a search is asked for in; none where the words ask about a browser. */
export function searchBrowser(text: string): InBrowser | null {
  const split = splitBrowser(text);
  if (split === null || split.explicit === true || AT_A_SITE.test(split.rest)) return split;
  return BROWSER_HELP.test(split.rest) ? null : split;
}

/** "open youtube in brave and search for cats": the words as "open youtube and search for cats", and the browser. */
export function youtubeInBrowser(text: string): InBrowser | null {
  const found = YOUTUBE_THEN.exec(text);
  if (found === null) return null;
  const [whole, opened = '', name = ''] = found;
  return { rest: `${opened}${text.slice(whole.length)}`, browser: browserNamed(name) };
}

/**
 * What is to be opened in a browser that is named, after the words that open one ("open youtube in brave", "open brave and go to
 * youtube"): `browserFirst` matches "open <browser> and …" with the browser as its first group.
 */
export function openedInBrowser(
  text: string,
  browserFirst: RegExp,
): { target: string; browser: BrowserAsked; exact: boolean } | null {
  const first = browserFirst.exec(text);
  if (first !== null) {
    const name = first[1] ?? '';
    const browser = browserNamed(name);
    // "open google and go to …": a search site, not a browser to open it in.
    if (browser === null && !name.endsWith('browser')) return null;
    const target = THEN_GO.exec(text.slice(first[0].length))?.[1];
    return target === undefined ? null : { target, browser, exact: true };
  }
  const split = splitBrowser(text) ?? andBrowser(text);
  if (split === null) return null;
  const verb = matchLeadingVerb(split.rest, BROWSER_VERBS);
  return verb === null ? null : { target: verb.rest, browser: split.browser, exact: verb.exact };
}

function andBrowser(text: string): InBrowser | null {
  const found = AND_BROWSER.exec(text);
  if (found === null) return null;
  const [, rest = '', name = ''] = found;
  return { rest, browser: browserNamed(name) };
}

/** Opens the address in the browser that was named, or in the default one. A stop that comes while it is looked for starts none. */
export const openIn = (
  ui: UiBridge,
  url: string,
  browser: BrowserId | undefined,
  signal: AbortSignal,
): Promise<boolean> =>
  browser === undefined ? ui.openExternal(url) : ui.openExternal(url, browser, { signal });

/** The browser to open for what was asked: "my browser" is the one that the memory says, when it says one. */
export function resolveBrowser(
  asked: BrowserAsked | undefined,
  ctx: RunContext,
): BrowserId | undefined {
  if (asked === 'mine') {
    const preference = ctx.services.memory?.browser();
    if (preference?.state !== 'known') return undefined;
    const named = browserNamed(preference.browser.toLowerCase());
    return named === null || named === 'mine' ? undefined : named;
  }
  return asked ?? undefined;
}

/**
 * " in Firefox", for speech. A browser that only the memory says ("my browser") is "your browser": what is spoken may go to a voice in the cloud, and the
 * memories go to another service only when the user allows it. The cards, which stay here, name it.
 */
export function spokenWhere(
  asked: BrowserAsked | undefined,
  browser: BrowserId | undefined,
): string {
  if (browser === undefined) return '';
  return ` in ${asked === 'mine' ? 'your browser' : BROWSER_TITLES[browser]}`;
}
