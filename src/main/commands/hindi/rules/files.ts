/** Rules for the files of this PC: finding them ("meri budget wali file dhundo") and picking one ("pehli wali kholo"). */
import type { Tok } from '../pipeline';
import { lightKey } from '../script';
import { NOISE, type Utterance } from '../utterance';
import { spoken, type Rule } from './common';

const keyOf = (token: Tok): string => lightKey(token.text.toLowerCase());

/** The nouns that name a file or a folder, and their English. */
const NOUNS: ReadonlyMap<string, string> = new Map(
  (
    [
      ['file', 'file फाइल फ़ाइल'],
      ['files', 'files फाइलें फ़ाइलें फाइलों फ़ाइलों'],
      ['folder', 'folder फोल्डर फ़ोल्डर'],
      ['folders', 'folders'],
      ['pdf', 'pdf पीडीएफ'],
      ['pdfs', 'pdfs'],
      ['document', 'document डॉक्यूमेंट दस्तावेज़'],
      ['documents', 'documents डॉक्यूमेंट्स'],
      ['photo', 'photo फोटो फ़ोटो तस्वीर'],
      ['photos', 'photos तस्वीरें'],
      ['picture', 'picture'],
      ['pictures', 'pictures पिक्चर्स'],
      ['video', 'video वीडियो'],
      ['videos', 'videos'],
      ['spreadsheet', 'spreadsheet excel एक्सेल'],
      ['presentation', 'presentation ppt प्रेजेंटेशन'],
    ] as const
  ).flatMap(([english, words]) => words.split(' ').map((word) => [lightKey(word), english])),
);
/** The nouns that only a file can be, whatever else is said. */
const FILE_NOUNS: ReadonlySet<string> = new Set(['file', 'files', 'folder', 'folders']);

/** The folders that can be looked in. */
const PLACES: ReadonlyMap<string, string> = new Map(
  (
    [
      ['downloads', 'downloads download डाउनलोड डाउनलोड्स'],
      ['documents', 'documents document डॉक्यूमेंट डॉक्यूमेंट्स'],
      ['desktop', 'desktop डेस्कटॉप'],
      ['pictures', 'pictures पिक्चर्स'],
      ['videos', 'videos'],
      ['music', 'music म्यूज़िक'],
    ] as const
  ).flatMap(([english, words]) => words.split(' ').map((word) => [lightKey(word), english])),
);

/** The English of the names that files often have, as Hindi writes them: a file is rarely named in Devanagari. */
const NAMES: ReadonlyMap<string, string> = new Map(
  (
    [
      ['budget', 'बजट'],
      ['resume', 'रिज्यूमे रिज़्यूमे रिज्यूम'],
      ['report', 'रिपोर्ट'],
      ['invoice', 'इनवॉइस'],
      ['bill', 'बिल'],
      ['ticket', 'टिकट'],
      ['certificate', 'सर्टिफिकेट'],
      ['marksheet', 'मार्कशीट'],
      ['project', 'प्रोजेक्ट'],
      ['aadhaar', 'आधार'],
    ] as const
  ).flatMap(([english, words]) => words.split(' ').map((word) => [lightKey(word), english])),
);

const POSSESSIVE = spoken('मेरा मेरी मेरे अपना अपनी अपने mera meri mere my apna apni apne');
const NAMED = spoken('नाम naam nam name');
const POINTING = spoken('वाला वाली वाले wala wali wale vala vali vale');
/** Words that join a name, a time or a place to the rest. */
const JOINING: ReadonlySet<string> = new Set(['KA', 'KO', 'IN', 'ON', 'FROM', 'ABOUT', 'THAT']);
const ABOUT = spoken('बारे baare bare');
const WEB = spoken('इंटरनेट ऑनलाइन वेब internet online web net');
/** Files are not what these are searched for in: those are other commands. */
const ELSEWHERE: ReadonlySet<string> = new Set([
  ...['NOTE', 'NOTES', 'TIMER', 'ALARM', 'REMINDER', 'REMIND', 'SCREEN', 'CIRCLE'],
  ...['NO', 'PAST', 'DEL'],
]);
const ENGINES: ReadonlySet<string> = new Set(['google', 'youtube', 'bing', 'file explorer']);

const isAppNotAName = (token: Tok): boolean =>
  token.sym === 'APP' && ENGINES.has(token.payload ?? '');

const joins = (token: Tok): boolean =>
  JOINING.has(token.sym) || POINTING.has(keyOf(token)) || ABOUT.has(keyOf(token));

/** The week, month or year that a word names. */
function periodOf(token: Tok): 'week' | 'month' | 'year' | null {
  const unit = token.text.toLowerCase();
  if (/^(?:hafte|hafta|week|हफ्ते|हफ़्ते|सप्ताह)$/.test(unit)) return 'week';
  if (/^(?:mahine|mahina|month|महीने)$/.test(unit)) return 'month';
  return /^(?:saal|sal|year|साल)$/.test(unit) ? 'year' : null;
}

/** "is" and "इस" before a week, month or year say "this", though "is" alone is the English "is". */
const isThisPeriod = (toks: readonly Tok[], at: number): boolean =>
  /^(?:is|iss|इस)$/i.test(toks[at]?.text ?? '') &&
  toks[at + 1] !== undefined &&
  periodOf(toks[at + 1] as Tok) !== null;

/** "kal ki", "pichle hafte ki": the time said, in the words the file search reads. */
function timeAt(words: readonly Tok[], at: number): { english: string; length: number } | null {
  const token = words[at] as Tok;
  if (token.sym === 'TODAY') return { english: 'from today', length: 1 };
  if (token.sym === 'TOMORROW') return { english: 'from yesterday', length: 1 };
  const which = /^(?:is|iss|this|इस)$/i.test(token.text)
    ? 'this'
    : token.sym === 'LAST' || /^(?:pichle|पिछले)$/i.test(token.text)
      ? 'last'
      : null;
  const next = words[at + 1];
  const period = next === undefined ? null : periodOf(next);
  return which === null || period === null
    ? null
    : { english: `from ${which} ${period}`, length: 2 };
}

/** "downloads mein", "documents folder se": the folder to look in. */
function placeAt(words: readonly Tok[], at: number): { english: string; length: number } | null {
  const place = PLACES.get(keyOf(words[at] as Tok));
  if (place === undefined) return null;
  const folder = NOUNS.get(keyOf(words[at + 1] ?? (words[at] as Tok))) === 'folder';
  const next = words[at + (folder ? 2 : 1)];
  if (next === undefined || !(joins(next) || folder)) return null;
  const length = (folder ? 2 : 1) + (joins(next) ? 1 : 0);
  if (place !== 'desktop') return { english: `in ${place}`, length };
  const on = next.sym === 'ON';
  return { english: on ? 'on desktop' : 'in desktop folder', length };
}

/** "... aur use kholo" after the search: what is found is opened. */
function thenOpen(words: readonly Tok[]): Tok[] | null {
  const open = words.findIndex((token) => token.sym === 'OPEN');
  if (open < 0) return null;
  const and = words.findIndex(
    (token) => token.sym === 'AND' || /^(?:phir|fir|फिर)$/.test(token.text),
  );
  if (and < 0 || and > open || open !== words.length - 1) return null;
  const between = words.slice(and + 1, open);
  return between.every((token) => /^(?:use|usko|isko|उसे|उसको|इसे)$/i.test(token.text))
    ? words.slice(0, and)
    : null;
}

/**
 * "meri budget wali file dhundo", "budget naam ki file khojo", "downloads mein pdf files dhundho": Hindi puts the noun
 * and the verb last, so the words are put in the order of "find my budget file in downloads".
 */
export const findFilesRule: Rule = (u) => {
  if (u.toks.some((t) => ELSEWHERE.has(t.sym) || isAppNotAName(t) || WEB.has(keyOf(t))))
    return null;
  const said = u.toks.filter((token, at) => !NOISE.has(token.sym) || isThisPeriod(u.toks, at));
  const opened = thenOpen(said);
  const words = opened ?? said;
  const verbs = words.filter((token) => token.sym === 'SEARCH' || token.sym === 'TELL');
  if (verbs.length === 0 || verbs.some((verb) => words.indexOf(verb) < words.length - 2))
    return null;
  const searches = verbs.some((verb) => /^(?:search|सर्च)$/i.test(verb.text));

  let time = '';
  let place = '';
  let mine = false;
  let named: Tok[] | null = null;
  const name: Tok[] = [];
  const nouns: string[] = [];
  let genitive = false;
  const rest = words.filter((token) => !verbs.includes(token));
  for (let at = 0; at < rest.length; at += 1) {
    const token = rest[at] as Tok;
    const when = timeAt(rest, at);
    const where = when === null ? placeAt(rest, at) : null;
    if (when !== null || where !== null) {
      if (when !== null) time = ` ${when.english}`;
      if (where !== null) place = ` ${where.english}`;
      at += (when ?? where)!.length - 1;
      if (when !== null && joins(rest[at + 1] ?? token)) at += 1;
      continue;
    }
    if (POSSESSIVE.has(keyOf(token))) mine = true;
    else if (NAMED.has(keyOf(token)) && name.length > 0 && nouns.length === 0) {
      named = name.splice(0);
    } else if (NOUNS.has(keyOf(token))) nouns.push(NOUNS.get(keyOf(token)) as string);
    else if (joins(token)) genitive ||= token.sym === 'KA' && name.length > 0;
    // A noun comes last: with words after it, the sentence is about something else.
    else if (nouns.length > 0) return null;
    else name.push(token);
  }

  const fileNoun = nouns.some((noun) => FILE_NOUNS.has(noun));
  if (verbs.some((verb) => verb.sym === 'TELL') && !fileNoun) return null;
  // "billi ki photo" is a photo of a cat, which is for the web; "meri goa ki photos" are the user's.
  const owned = mine || time !== '' || place !== '';
  if (!fileNoun && place === '' && (nouns.length === 0 || (genitive && !owned))) return null;
  const english = (token: Tok): string =>
    NAMES.get(keyOf(token)) ?? (token.kind === 'lat' ? token.text.toLowerCase() : token.text);
  const subject =
    named === null
      ? [...name.map(english), ...nouns].join(' ')
      : `${nouns.some((noun) => noun.startsWith('folder')) ? 'folders' : 'files'} named ${[...named, ...name].map(english).join(' ')}`;
  if (subject === '') return null;
  const verb = searches ? 'search for' : 'find';
  const then = opened === null ? '' : ' and open it';
  return `${verb} ${mine ? 'my ' : ''}${subject}${time}${place}${then}`;
};

const ORDINALS: ReadonlyMap<string, string> = new Map(
  (
    [
      ['first', 'pehla pehli pahla pahli पहला पहली first'],
      ['second', 'doosra doosri dusra dusri दूसरा दूसरी दूसरे second'],
      ['third', 'teesra teesri tisra tisri तीसरा तीसरी third'],
      ['fourth', 'chautha chauthi चौथा चौथी fourth'],
      [
        'fifth',
        'paanchva paanchvi panchva panchvi paanchwa paanchwi पांचवा पांचवी पांचवां पांचवीं fifth',
      ],
      ['sixth', 'chhatha chhathi chatha chathi छठा छठी'],
      ['seventh', 'saatva saatvi saatwa saatwi सातवा सातवी सातवां सातवीं'],
      ['eighth', 'aathva aathvi aathwa aathwi आठवा आठवी आठवां आठवीं'],
      ['ninth', 'nauva nauvi nauwa नौवा नौवी नौवां नौवीं'],
      ['tenth', 'dasva dasvi daswa दसवा दसवी दसवां दसवीं'],
    ] as const
  ).flatMap(([english, words]) => words.split(' ').map((word) => [lightKey(word), english])),
);
/** "pehle" is "the first" only of something: alone it is "before". */
const FIRST_OF = spoken('पहले pehle pahle');
const NUMBER_WORD = spoken('नंबर नम्बर number nambar');
const THAT_ONE = spoken('वो वह ये यह wo woh vo voh ye yeh');
const IT = spoken('उसे उसको इसे इसको usko isko');
const PICK_VERBS: ReadonlySet<string> = new Set(['OPEN', 'START', 'PLAY']);

/** Each word of a pick as one code, so that the whole of it is matched at once. */
function codes(u: Utterance): string {
  const toks = u.toks;
  const out: string[] = [];
  for (let at = 0; at < toks.length; at += 1) {
    const token = toks[at] as Tok;
    const key = keyOf(token);
    const next = toks[at + 1];
    // "number do" is number two, though "do" alone is only "do".
    if (NUMBER_WORD.has(key) && next?.value !== undefined) {
      out.push(`N${next.value}`);
      at += 1;
    } else if (token.value !== undefined && NUMBER_WORD.has(keyOf(next ?? token))) {
      out.push(`N${token.value}`);
      at += 1;
    } else if (ORDINALS.has(key)) out.push(`O${ORDINALS.get(key)}`);
    else if (FIRST_OF.has(key)) out.push('Ofirst?');
    else if (POINTING.has(key)) out.push('W');
    else if (NOUNS.has(key)) out.push(`F${NOUNS.get(key)}`);
    else if (token.sym === 'APP' && token.payload === 'file explorer') out.push('E');
    else if (THAT_ONE.has(key)) out.push('T');
    else if (IT.has(key)) out.push('I');
    else if (PICK_VERBS.has(token.sym)) out.push('P');
    else if (token.sym === 'TELL') out.push('S');
    else if (token.sym === 'IN' || token.sym === 'ON') out.push('in');
    else if (token.sym !== 'KO' && !NOISE.has(token.sym)) out.push('?');
  }
  return out.join(' ');
}

/** "pehli wali kholo", "doosri file kholo", "number do kholo", "usko explorer mein dikhao". */
export const foundFileRule: Rule = (u) => {
  if (u.has('NO', 'PAST')) return null;
  const words = codes(u);
  const which = String.raw`(?:O(\w+)(\?)?|N(\d{1,2}))( W)?(?: F(file|folder))?`;
  const open = new RegExp(`^${which} P$`).exec(words);
  const show = new RegExp(`^${which}(?: E)? (?:in )?S$`).exec(words);
  const picked = open ?? (show !== null && words.includes('E') ? show : null);
  if (picked !== null) {
    const [, ordinal, alone, number, pointing, noun] = picked;
    if (alone !== undefined && pointing === undefined && noun === undefined) return null;
    const one = number === undefined ? `the ${ordinal} ${noun ?? 'one'}` : `number ${number}`;
    return open !== null ? `open ${one}` : `show ${one} in explorer`;
  }
  const that = /^T W(?: F(file|folder))? P$/.exec(words);
  if (that !== null) return `open that ${that[1] ?? 'one'}`;
  return /^I E (?:in )?S$/.test(words) ? 'show it in explorer' : null;
};
