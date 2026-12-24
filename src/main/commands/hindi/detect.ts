/** Tells Hindi / Hinglish from English before any work is done on an utterance. */
import { HINGLISH_MARKERS } from '@shared/assistant/hinglish';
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

/** 'hi' for Devanagari text, for Latin text with a romanised Hindi word (`HINGLISH_MARKERS`) and for a `ROMAN_PHRASE`, otherwise 'en'. */
export function detectLocale(text: string): 'en' | 'hi' {
  if (hasDevanagari(text) || ROMAN_PHRASE.test(text)) return 'hi';
  const words = text.toLowerCase().match(LATIN_WORD);
  if (words === null) return 'en';
  return words.some((word) => MARKERS.has(word)) ? 'hi' : 'en';
}
