// ---------------------------------------------------------------------------
// Normalisation: what the command engine reads of what was typed or said. It is here, and not with the commands, because the bar reads
// the same way what it hears (see stopWords.ts): a stop is a stop for both, and not one for the commands and another for the bar.
// ---------------------------------------------------------------------------

/** User text after normalisation (see `normalizeInput`). */
export interface NormalizedInput {
  /** Original text exactly as received. */
  raw: string;
  /**
   * Lower-cased, wake phrase / politeness fillers removed, whitespace collapsed,
   * trailing punctuation removed. Keeps %, :, ., ', + - * / ^ ( ) inside the text.
   */
  text: string;
  /** `text` split on whitespace. */
  tokens: string[];
}

const WAKE_PREFIX = /^(?:(?:hey|ok|okay|hi|hello|yo)[\s,]+)?bee[\s-]?keepers?\b[\s,:.!-]*/;
const LEADING_FILLERS: readonly RegExp[] = [
  /^(?:please|pls|kindly|just|um+|uh+|hmm+|er+|so|well|okay|ok|and)\b[\s,]*/,
  /^(?:can|could|would|will) you(?: please)?\b[\s,]*/,
  /^i(?:'d| would| will| want| need|'ll)(?: like)?(?: you)? to\b[\s,]*/,
  /^i want\b(?= (?:the|a|an|you)\b)[\s,]*/,
  /^(?:go ahead and|try to|let's|let us)\b[\s,]*/,
];
/** "said volume to thirty": only for a level, which is changed back as easily; a near miss of "set" starts no timer, alarm or reminder. */
const HEARD_SAID = /^said (?=(?:(?:the|my) )?(?:volume|brightness|sound)\b)/;
/**
 * Windows heard "brave browser" as "bray browser". It is repaired only where a browser is opened or closed ("open bray
 * browser", "… and close bray browser"), named as the place ("search cats in bray browser", "open youtube and bray
 * browser") or said alone, so that words to be found ("notes about how to open bray browser") and quoted ones stay as
 * said. The browser heard is the group that took something, and ends the match.
 */
const MISHEARD_BRAVE =
  /(?:^|\band |\bthen )(?:(?:also|please|then|now) )*(?:open(?: up)?|launch|start(?: up)?|run|close|quit|exit|kill|minimi[sz]e|maximi[sz]e|restore|focus(?: on)?|show(?: me)?|(?:switch(?: over)?|go(?: back)?) to|bring up|pull up|fire up|boot up|take me to|load) (?:(?:the|my) )?((?:bray|braves) browser)\b(?!\.\w)|^(?:search|find|look ?up|google|bing) (?:on|in|using|with) (?:(?:the|my) )?((?:bray|braves) browser)(?= for\b)|(?<!\bnote )(?<!\bnotes )\b(?:in|on|using|with|via|through|inside|and) (?:(?:the|my) )?((?:bray|braves) browser)(?=(?: (?:instead|now|again|too))?$| (?:and|then)\b)/g;
const MISHEARD_BRAVE_ALONE = /^(?:bray|braves) browser$/;
const QUOTED_SPAN = /"[^"]*"|(?<!\S)'[^']*'(?=\s|$)/g;

function repairBrave(text: string): string {
  // What is in quotes is wanted as it was said: x's of the same length stand for it.
  const masked = text.replace(QUOTED_SPAN, (quoted) => 'x'.repeat(quoted.length));
  let repaired = '';
  let last = 0;
  for (const found of masked.matchAll(MISHEARD_BRAVE)) {
    const heard = found[1] ?? found[2] ?? found[3] ?? '';
    const at = found.index + found[0].length - heard.length;
    repaired += `${text.slice(last, at)}brave browser`;
    last = at + heard.length;
  }
  return (repaired + text.slice(last)).replace(MISHEARD_BRAVE_ALONE, 'brave browser');
}
const TRAILING_FILLERS = /[\s,]*\b(?:please|pls|for me|thanks|thank you|right now)$/;
/** Punctuation at the end, but not the colon of a drive named there ("in d:", "on my d:", "drive d:"): without it, it is no drive. */
const TRAILING_MARKS =
  /(?:[\s?!.,;]|(?<!\b(?:in|on|from|under|of|through|across|inside|within|drive)(?: (?:my|the|your))? [a-z]):)+$/;

/** Lower-cases and strips wake phrases, politeness fillers and trailing punctuation. */
export function normalizeInput(raw: string): NormalizedInput {
  let text = raw
    .normalize('NFKC')
    .replace(/[\u2018\u2019\u201b]/g, "'")
    .replace(/[\u201c\u201d]/g, '"')
    .replace(/[\u2013\u2014]/g, '-')
    .toLowerCase()
    // The offline recognizer has no "youtube", and writes the two words.
    .replace(/\byou tube\b/g, 'youtube')
    .replace(/\s+/g, ' ')
    .trim();

  text = text.replace(WAKE_PREFIX, '');
  for (let pass = 0; pass < 4; pass += 1) {
    const before = text;
    for (const filler of LEADING_FILLERS) text = text.replace(filler, '');
    if (text === before) break;
  }
  // The offline recognizer may write "said" for the "set" that begins a request.
  text = text.replace(HEARD_SAID, 'set ');
  for (let pass = 0; pass < 3; pass += 1) {
    const before = text;
    text = text.replace(TRAILING_FILLERS, '').replace(TRAILING_MARKS, '');
    if (text === before) break;
  }
  // Nor does the offline recognizer always hear "Brave".
  text = repairBrave(text.replace(/\s+/g, ' ').trim());

  return { raw, text, tokens: text.length === 0 ? [] : text.split(' ') };
}
