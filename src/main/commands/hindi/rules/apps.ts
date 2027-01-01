/** Rules for apps and the web: open / close an app or site, web search, YouTube. */
import { findKnownSite } from '../../apps-web/sites';
import type { Tok } from '../pipeline';
import { lightKey } from '../script';
import { NOISE, Utterance } from '../utterance';
import { accounted, isStatement, nameOf, SONG, type Rule } from './common';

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

/** "phir" joining two requests ("phir bhi …" is a title). */
function isThen(toks: readonly Tok[], at: number): boolean {
  const word = toks[at]?.text.toLowerCase() ?? '';
  return THEN.has(word) && !/^(?:bhi|भी)$/i.test(toks[at + 1]?.text ?? '');
}

/** The last word of "kholo", "khol ke" or "open karo aur phir" before what follows. */
function pastGlue(u: Utterance, open: number): number {
  let end = open;
  for (;;) {
    const next = u.toks[end + 1];
    if (next === undefined) return end;
    if (!(
      NOISE.has(next.sym) ||
      next.sym === 'AND' ||
      next.sym === 'KA' ||
      isThen(u.toks, end + 1)
    ))
      return end;
    end += 1;
  }
}

const LEAD_SYMS: ReadonlySet<string> = new Set(['AND', 'AGAIN', 'THODA', 'TODAY']);
const LEAD_WORDS = /^(?:chalo|phir|fir|jaldi|sabse|pehle|चलो|फिर|जल्दी|सबसे|पहले)$/;

/**
 * Whether the words before `end` only lead up to a request ("please", "chalo", "jaldi se", "ek kaam karo", "kya aap"), and
 * are not about it ("translate youtube kholo …").
 */
function framed(toks: readonly Tok[], end: number): boolean {
  return toks.slice(0, end).every((token, at) => {
    const word = token.text.toLowerCase();
    const next = toks[at + 1]?.sym;
    return (
      NOISE.has(token.sym) ||
      OBJECT_GLUE.includes(token.sym) ||
      LEAD_SYMS.has(token.sym) ||
      LEAD_WORDS.test(word) ||
      (token.sym === 'FROM' && /^(?:jaldi|जल्दी)$/i.test(toks[at - 1]?.text ?? '')) ||
      (/^(?:kaam|kam|काम)$/.test(word) && next === 'DO') ||
      (token.sym === 'WHAT' && next === 'YOU')
    );
  });
}

/** Verbs that open or run what is named before them ("chrome chalao", "github pe jao"). */
const LAUNCH: ReadonlySet<string> = new Set(['OPEN', 'START', 'PLAY', 'GO']);

const isSite = (token: Tok): boolean => findKnownSite(token.payload ?? '') !== null;

/** What is asked between "aur", "phir" and the verbs: "chrome aur notepad kholo" is "chrome" and "notepad". */
function partsOf(toks: readonly Tok[]): Tok[][] {
  const parts: Tok[][] = [[]];
  toks.forEach((token, at) => {
    if (token.sym === 'AND' || LAUNCH.has(token.sym) || isThen(toks, at)) parts.push([]);
    else if (!NOISE.has(token.sym) && token.sym !== 'APPW') parts[parts.length - 1]?.push(token);
  });
  return parts.filter((part) => part.length > 0);
}

/**
 * The words of a part that only says what to open ("chrome", "github.com", "github dot com"), else null. "youtube pe
 * chrome" searches YouTube for it; "brave mein github.com" opens it in Brave.
 */
function toOpen(part: readonly Tok[]): Tok[] | null {
  const placed = (at: number): boolean => ['ON', 'IN'].includes(part[at + 1]?.sym ?? '');
  const named = part.filter(
    (token, at) => !OBJECT_GLUE.includes(token.sym) && !(browserOf(token) !== null && placed(at)),
  );
  const searched = part.some(
    (token, at) => token.sym === 'APP' && browserOf(token) === null && placed(at),
  );
  if (named.length === 0 || (searched && named.length > 1)) return null;
  const dot = named.some((token) => token.sym === 'DOT');
  const kinds = dot ? ['APP', 'W', 'DOT'] : ['APP', 'DOMAIN'];
  return named.every((token) => kinds.includes(token.sym)) ? named : null;
}

/**
 * "brave kholo aur youtube chalao", "chrome khol ke … search karo": the browser is opened for the web page or search that
 * follows, so it is read as that in the browser. Not for another app to start ("chrome kholo aur notepad kholo" is two
 * commands); an app named in what is searched for is none ("… aur firefox ke features search karo").
 */
function openedFirst(u: Utterance): { browser: string; rest: Utterance } | null {
  const at = u.toks.findIndex((token) => browserOf(token) !== null);
  const named = u.toks[at];
  if (named === undefined || !framed(u.toks, at)) return null;
  const open = BROWSER_WORD.test(u.toks[at + 1]?.text ?? '') ? at + 2 : at + 1;
  if (u.toks[open]?.sym !== 'OPEN') return null;
  const rest = u.toks.slice(pastGlue(u, open) + 1);
  const web = rest.some(
    (t) => ['SEARCH', 'DOMAIN'].includes(t.sym) || (t.sym === 'APP' && isSite(t)),
  );
  const another = partsOf(rest).some((part) =>
    toOpen(part)?.some((token) => token.sym === 'APP' && !isSite(token)),
  );
  if (!web || another) return null;
  const toks = [...u.toks.slice(0, at), ...rest];
  return { browser: browserOf(named) ?? '', rest: new Utterance(toks) };
}

/** The first browser that a place follows ("brave mein", "edge browser par"): where it was said, its name, and the words without the two. */
function placedIn(toks: readonly Tok[]): { at: number; browser: string; rest: Tok[] } | null {
  const placed = (index: number): number =>
    BROWSER_WORD.test(toks[index + 1]?.text ?? '') ? index + 2 : index + 1;
  const at = toks.findIndex((token, index) => {
    const place = toks[placed(index)]?.sym;
    return browserOf(token) !== null && (place === 'IN' || place === 'ON');
  });
  const named = toks[at];
  if (named === undefined) return null;
  const rest = [...toks.slice(0, at), ...toks.slice(placed(at) + 1)];
  return { at, browser: browserOf(named) ?? '', rest };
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
    // The first browser that a place follows: "firefox ke features chrome mein …" is Chrome.
    const placed = placedIn(u.toks);
    if (placed === null) return rule(u);
    const { browser, rest } = placed;
    const read = rule(new Utterance(rest));
    if (read !== null) return `${read} in ${browser}`;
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

/** The words with a song word ("gaana kholo") read as a name: its sound makes it a unit or a sum in the vocabulary. */
function songNamed(u: Utterance): Utterance {
  return new Utterance(
    u.toks.map((token) =>
      SONG.has(lightKey(token.text.toLowerCase())) ? { ...token, sym: 'W' } : token,
    ),
  );
}

const openTarget: Rule = (raw) => {
  const u = songNamed(raw);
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

export const closeRule: Rule = (raw) => {
  const u = songNamed(raw);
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
  if (!framed(u.toks, engineAt)) return null;
  // What is played, not another app or site to open ("youtube kholo aur chrome chalao").
  let start = pastGlue(u, openAt) + 1;
  const after = u.toks.slice(start);
  const spoken = after.filter((token) => !NOISE.has(token.sym));
  if (spoken[spoken.length - 1]?.sym !== 'PLAY' || partsOf(after).some((part) => toOpen(part))) {
    return null;
  }
  // "youtube kholo aur youtube pe lofi chalao": said again, it only says where.
  if (u.toks[start]?.payload === 'youtube' && ['ON', 'IN'].includes(u.toks[start + 1]?.sym ?? '')) {
    start += 2;
  }
  const query = queryOf(u, new Set([...u.toks.keys()].slice(0, start)));
  return query === null ? null : `play ${query} on youtube`;
}

const ENGINES = ['youtube', 'google', 'bing'];
const isEngine = (token: Tok): boolean =>
  token.sym === 'APP' && ENGINES.includes(token.payload ?? '');

/**
 * "youtube kholo aur github.com chalao", "google kholo aur notepad kholo": two things to open. As said it would be a search
 * of the first site ("youtube …"), so it is read as the openings, which are done in turn. A browser said with them
 * ("brave mein …") opens each page in it; one said after an opening ("… aur brave mein github.com …"), the pages after it.
 */
export const openTwoRule: Rule = (u) => {
  if (u.has('NO', 'PAST')) return null;
  // "brave mein" only says where.
  const placed = placedIn(u.toks);
  const toks = placed?.rest ?? u.toks;
  const from =
    placed !== null && u.toks.slice(0, placed.at).some((token) => LAUNCH.has(token.sym))
      ? placed.at
      : 0;
  const at = toks.findIndex(isEngine);
  if (at < 0 || !framed(toks, at)) return null;
  const rest = toks.slice(at);
  const spoken = rest.filter((token) => !NOISE.has(token.sym));
  if (!LAUNCH.has(spoken[spoken.length - 1]?.sym ?? '')) return null;
  const parts = partsOf(rest);
  const opened = parts.map(toOpen).filter((named) => named !== null);
  if (parts.length < 2 || opened.length < parts.length) return null;
  // Each opening: its name, whether it is a page, and where it was said.
  const names = opened.flatMap((named) => {
    const dot = named.find((token) => token.sym === 'DOT');
    if (dot === undefined) {
      return named.map((token) => ({
        name: token.payload ?? token.text,
        page: token.sym === 'DOMAIN' || isSite(token),
        saidAt: toks.indexOf(token),
      }));
    }
    const name = named.filter((token) => token.sym !== 'DOT').map(nameOf);
    const saidAt = toks.findIndex((token) => token === named[0]);
    return [
      { name: `${name.join('').replace(/\s+/g, '')}${dot.payload ?? ''}`, page: true, saidAt },
    ];
  });
  const anyAfter = names.some((one) => one.page && one.saidAt >= from);
  return names
    .map(({ name, page, saidAt }) =>
      placed !== null && page && (saidAt >= from || !anyAfter)
        ? `open ${name} in ${placed.browser}`
        : `open ${name}`,
    )
    .join(' and ');
};

const searchWords: Rule = (u) => {
  if (u.has('NO', 'PAST')) return null;
  // "youtube band karo" stops or closes it: not a search for "band" ("band baaja baraat chalao" plays).
  const off = u.toks.some((token, i) => token.sym === 'OFF' && u.toks[i + 1]?.sym === 'DO');
  if (off && !u.has('PLAY', 'SEARCH')) return null;
  const engineAt = u.toks.findIndex(isEngine);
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
