/** Tells Hindi / Hinglish from English before any work is done on an utterance. */
import { HINGLISH_MARKERS } from '@shared/assistant/hinglish';
import { normalizeInput } from '@shared/assistant/normalize';
import { lookupWord } from './lexicon';
import { hasDevanagari } from './script';

const MARKERS: ReadonlySet<string> = new Set(HINGLISH_MARKERS);

const LATIN_WORD = /[a-z]+(?:['\u2019-][a-z]+)*/g;

/**
 * Hinglish that has no marker: a romanised number of time ("paanch minute", "do ghante baad"; "minute" is English),
 * "ruk jao" ("ruk" alone is no stop), "next gaana" ("open gaana", the app, is English), "alarm hata do", "phir se bolo"
 * and "notepad par jao".
 */
const ROMAN_PHRASE =
  /^\s*(?:(?:ek|do|teen|chaar|paanch|panch|paach|chhe|chhah|saat|aath|nau|das|dus|pandrah|bees|tees)\s+(?:minutes?|mins?|seconds?|secs?|hours?|ghanta|ghante)(?:\s+(?:ke\s+liye|ka|baad))?|ruk\s+(?:jao|ja|jaiye)|(?:next|previous)\s+(?:gaana|gaane)|(?:alarm|timer|reminder)s?\s+hata(?:\s+(?:do|dijiye|dena))?|(?:phir|fir)\s+se\s+bolo|[a-z]+\s+(?:par|pe)\s+jao)[\s.!?]*$/i;

/**
 * A `ROMAN_PHRASE` without the wake words, politeness and fillers around it ("Hey Beekeeper, ruk jao please" and "ruk jao
 * yaar" are "ruk jao"), else null.
 */
export function romanPhrase(text: string): string | null {
  const words = normalizeInput(text)
    .text.split(/[\s,]+/)
    .filter(Boolean);
  const filler = (word: string | undefined): boolean =>
    word !== undefined && lookupWord(word, 'lat')?.sym === 'FILLER';
  while (filler(words[0])) words.shift();
  while (filler(words[words.length - 1])) words.pop();
  const phrase = words.join(' ');
  return ROMAN_PHRASE.test(phrase) ? phrase : null;
}

/** 'hi' for Devanagari text, for Latin text with a romanised Hindi word (`HINGLISH_MARKERS`) and for a `ROMAN_PHRASE`, otherwise 'en'. */
export function detectLocale(text: string): 'en' | 'hi' {
  if (hasDevanagari(text) || romanPhrase(text) !== null) return 'hi';
  const words = text.toLowerCase().match(LATIN_WORD);
  if (words === null) return 'en';
  return words.some((word) => MARKERS.has(word)) ? 'hi' : 'en';
}
