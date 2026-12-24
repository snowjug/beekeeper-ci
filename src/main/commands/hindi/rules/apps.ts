/** Rules for apps and the web: open / close an app or site, web search, YouTube. */
import { findKnownSite } from '../../apps-web/sites';
import type { Tok } from '../pipeline';
import { NOISE, Utterance } from '../utterance';
import { accounted, isStatement, nameOf, type Rule } from './common';

const OBJECT_GLUE = ['KO', 'KA', 'ME', 'MY', 'ON', 'IN', 'FOR', 'NOW', 'THAT', 'PUT'];

/** The browsers that a page or a search may be asked for in ("brave mein youtube kholo"). */
const BROWSER_APPS: ReadonlySet<string> = new Set(['chrome', 'edge', 'firefox', 'brave']);
const BROWSER_WORD = /^(?:browser|ब्राउज़र|ब्राउजर)$/;

/** The browser that a word names; "edge" alone is no app of the vocabulary, but before "mein" it is the browser. */
function browserOf(token: Tok): string | null {
  if (token.sym === 'APP')
    return BROWSER_APPS.has(token.payload ?? '') ? (token.payload ?? null) : null;
  return token.text.toLowerCase() === 'edge' ? 'edge' : null;
}

const THEN: ReadonlySet<string> = new Set(['phir', 'fir', 'फिर']);

/** The last word of "kholo", "khol ke" or "open karo aur phir" before what follows ("phir bhi …" is a title). */
function pastGlue(u: Utterance, open: number): number {
  let end = open;
  for (;;) {
    const next = u.toks[end + 1];
    if (next === undefined) return end;
    const then =
      THEN.has(next.text.toLowerCase()) && !/^(?:bhi|भी)$/i.test(u.toks[end + 2]?.text ?? '');
    if (!(NOISE.has(next.sym) || next.sym === 'AND' || next.sym === 'KA' || then)) return end;
    end += 1;
  }
}

/**
 * "brave kholo aur youtube chalao", "chrome khol ke … search karo": the browser is opened for the web page or search that
 * follows, so it is read as that in the browser. Not for another app ("chrome kholo aur notepad kholo" is two commands).
 */
function openedFirst(u: Utterance): { browser: string; rest: Utterance } | null {
  const at = u.toks.findIndex((token) => browserOf(token) !== null);
  const named = u.toks[at];
  if (named === undefined) return null;
  const open = BROWSER_WORD.test(u.toks[at + 1]?.text ?? '') ? at + 2 : at + 1;
  if (u.toks[open]?.sym !== 'OPEN') return null;
  const rest = u.toks.slice(pastGlue(u, open) + 1);
  const site = (token: Tok): boolean => findKnownSite(token.payload ?? '') !== null;
  const web = rest.some(
    (t) => ['SEARCH', 'DOMAIN'].includes(t.sym) || (t.sym === 'APP' && site(t)),
  );
  if (!web || rest.some((token) => token.sym === 'APP' && !site(token))) return null;
  const toks = [...u.toks.slice(0, at), ...rest];
  return { browser: browserOf(named) ?? '', rest: new Utterance(toks) };
}

/** What `rule` reads of the words without "<browser> mein/par", in that browser; else what it reads of all of them. */
const inBrowser =
  (rule: Rule): Rule =>
  (u) => {
    const first = openedFirst(u);
    if (first !== null) {
      const read = rule(first.rest);
      return read === null ? null : `${read} in ${first.browser}`;
    }
    const placed = (index: number): number =>
      BROWSER_WORD.test(u.toks[index + 1]?.text ?? '') ? index + 2 : index + 1;
    // The first browser that a place follows: "firefox ke features chrome mein …" is Chrome.
    const at = u.toks.findIndex((token, index) => {
      const place = u.toks[placed(index)]?.sym;
      return browserOf(token) !== null && (place === 'IN' || place === 'ON');
    });
    const named = u.toks[at];
    if (named === undefined) return rule(u);
    const rest = [...u.toks.slice(0, at), ...u.toks.slice(placed(at) + 1)];
    const read = rule(new Utterance(rest));
    if (read !== null) return `${read} in ${browserOf(named) ?? ''}`;
    // The browser alone ("chrome mein kholo") is what is opened. With something else said, the browser is not read as it: "brave mein youtube search
    // karo" searches for no "brave".
    return rest.some((token) => ['APP', 'W', 'DOMAIN', 'SEARCH'].includes(token.sym))
      ? null
      : rule(u);
  };

// ---------------------------------------------------------------------------
// Open and close: "यूट्यूब खोलो", "ओपन क्रोम", "क्रोम बंद करो", "github.com खोलो"
// ---------------------------------------------------------------------------

/** "chrome pe switch karo": that app is brought to the front. */
function switchedTo(u: Utterance): string | null {
  const at = u.toks.findIndex((token) => /^(?:switch|स्विच)$/i.test(token.text));
  if (at < 0 || !u.has('ON', 'KO')) return null;
  const apps = u.toks.filter((token) => token.sym === 'APP');
  const rest = u.toks.filter((token, i) => i !== at && token.sym !== 'APP');
  if (rest.some((t) => !NOISE.has(t.sym) && !OBJECT_GLUE.includes(t.sym))) return null;
  return apps.length === 1 ? `switch to ${apps[0]?.payload ?? ''}` : null;
}

const openTarget: Rule = (u) => {
  const goes = u.has('GO') && u.has('ON', 'KO');
  if (u.has('NO', 'PAST')) return null;
  const switched = switchedTo(u);
  if (switched !== null) return switched;
  if (!(u.has('OPEN', 'START', 'PLAY') || goes)) return null;
  const apps = u.toks.filter((token) => token.sym === 'APP');
  const words = u.toks.filter((token) => token.sym === 'W');
  const allowed = [
    'OPEN',
    'START',
    'PLAY',
    'GO',
    ...OBJECT_GLUE,
    'APP',
    'APPW',
    'W',
    'DOMAIN',
    'DOT',
    'PHOTO',
  ];
  if (!accounted(u, allowed)) return null;

  const domain = u.find('DOMAIN');
  if (domain !== undefined) return `open ${domain.payload ?? domain.text}`;
  const dot = u.find('DOT');
  if (dot !== undefined) {
    const named = u.toks.filter((token) => token.sym === 'APP' || token.sym === 'W');
    const name = named.map(nameOf).join('').replace(/\s+/g, '');
    return name === '' ? null : `open ${name}${dot.payload ?? ''}`;
  }
  if (apps.length === 1 && words.length === 0) return `open ${apps[0]?.payload ?? ''}`;
  if (apps.length === 0 && u.has('PHOTO') && words.length === 0) return 'open photos';
  if (u.has('OPEN') && apps.length === 0 && words.length >= 1 && words.length <= 3) {
    return `open ${words.map(nameOf).join(' ')}`;
  }
  return null;
};

export const closeRule: Rule = (u) => {
  if (u.has('NO', 'PAST') || isStatement(u) || !u.has('OFF')) return null;
  const apps = u.toks.filter((token) => token.sym === 'APP');
  const words = u.toks.filter((token) => token.sym === 'W');
  if (!accounted(u, ['OFF', ...OBJECT_GLUE, 'APP', 'APPW', 'W'])) return null;
  if (apps.length === 1 && words.length === 0) return `close ${apps[0]?.payload ?? ''}`;
  // An unknown Devanagari word could be anything ("दरवाज़ा"): only Latin names are closed.
  const latin =
    words.length >= 1 && words.length <= 2 && words.every((word) => word.kind === 'lat');
  return apps.length === 0 && latin
    ? `close ${words.map((word) => word.text.toLowerCase()).join(' ')}`
    : null;
};

// ---------------------------------------------------------------------------
// Search: "गूगल पर X सर्च करो", "यूट्यूब पर X चलाओ", "X सर्च करो"
// ---------------------------------------------------------------------------

/** Sentence frame words that never belong to the text being searched for. */
const QUERY_EDGE: ReadonlySet<string> = new Set([
  ...[...NOISE].filter((sym) => sym !== 'BE' && sym !== 'HOTA'),
  'ME',
  'MY',
  'ON',
  'KO',
  'KA',
  'IN',
  'FOR',
  'SEARCH',
  'PLAY',
  'SET',
  'START',
  'AND',
  'THAT',
  'NOW',
  'ABOUT',
  'TELL',
  'GO',
]);
/** Searching these is a job for other commands (notes, reminders, screen search). */
const NOT_A_WEB_QUERY = [
  'NOTE',
  'NOTES',
  'TIMER',
  'ALARM',
  'REMINDER',
  'REMIND',
  'SCREEN',
  'CIRCLE',
];

function queryOf(u: Utterance, used: ReadonlySet<number>): string | null {
  const kept = u.toks.map((_, index) => index).filter((index) => !used.has(index));
  while (kept.length > 0 && QUERY_EDGE.has(u.toks[kept[0] ?? 0]?.sym ?? '')) kept.shift();
  while (kept.length > 0 && QUERY_EDGE.has(u.toks[kept[kept.length - 1] ?? 0]?.sym ?? '')) {
    kept.pop();
  }
  const tokens = kept.map((index) => u.toks[index]);
  if (tokens.some((token) => token !== undefined && NOT_A_WEB_QUERY.includes(token.sym))) {
    return null;
  }
  const text = tokens
    .map((token) => token?.text ?? '')
    .join(' ')
    .trim();
  return text === '' ? null : text;
}

/** "wahi youtube pe chalao", "yahi wala …" only point; with nothing to point at, the site is just opened. */
const POINTS: ReadonlySet<string> = new Set([
  ...['wahi', 'vahi', 'wohi', 'yahi', 'wala', 'wali', 'wale'],
  ...['वही', 'यही', 'वाला', 'वाली', 'वाले'],
]);

/** "youtube kholo aur lofi chalao", "youtube khol ke gaane bajao": the site is opened to play what comes after. */
function playedOnceOpen(u: Utterance, engineAt: number): string | null {
  const openAt = u.toks.findIndex((token, index) => index > engineAt && token.sym === 'OPEN');
  const between = u.toks.slice(engineAt + 1, openAt);
  if (openAt < 0 || between.some((t) => !OBJECT_GLUE.includes(t.sym) && !NOISE.has(t.sym))) {
    return null;
  }
  // What is played, not another app to start ("youtube kholo aur chrome chalao").
  const after = u.toks.slice(openAt + 1);
  const spoken = after.filter((token) => !NOISE.has(token.sym));
  if (after.some((token) => token.sym === 'APP') || spoken[spoken.length - 1]?.sym !== 'PLAY') {
    return null;
  }
  const query = queryOf(u, new Set([...u.toks.keys()].slice(0, pastGlue(u, openAt) + 1)));
  return query === null ? null : `play ${query} on youtube`;
}

const searchWords: Rule = (u) => {
  if (u.has('NO', 'PAST')) return null;
  // "youtube band karo" stops or closes it: not a search for "band" ("band baaja baraat chalao" plays).
  const off = u.toks.some((token, i) => token.sym === 'OFF' && u.toks[i + 1]?.sym === 'DO');
  if (off && !u.has('PLAY', 'SEARCH')) return null;
  const engineAt = u.toks.findIndex(
    (token) => token.sym === 'APP' && ['youtube', 'google', 'bing'].includes(token.payload ?? ''),
  );
  const engine = engineAt >= 0 ? u.toks[engineAt]?.payload : undefined;
  if (u.has('OPEN')) return engine === 'youtube' ? playedOnceOpen(u, engineAt) : null;
  const used = new Set<number>(engineAt >= 0 ? [engineAt] : []);
  const points = (query: string): boolean =>
    query
      .toLowerCase()
      .split(' ')
      .every((word) => POINTS.has(word));

  if (engine === 'youtube') {
    const query = queryOf(u, used);
    if (query === null) return null;
    if (points(query)) return 'open youtube';
    if (u.has('SEARCH')) return `search youtube for ${query}`;
    return u.has('PLAY', 'SET', 'START') ? `play ${query} on youtube` : `youtube ${query}`;
  }
  if (engine !== undefined) {
    const query = queryOf(u, used);
    if (query === null || !u.has('SEARCH', 'ON')) return null;
    return points(query) ? `open ${engine}` : `${engine} ${query}`;
  }
  if (!u.has('SEARCH')) return null;
  const query = queryOf(u, used);
  return query === null ? null : `search for ${query}`;
};

export const openRule: Rule = inBrowser(openTarget);
export const searchRule: Rule = inBrowser(searchWords);
