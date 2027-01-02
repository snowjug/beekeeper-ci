/** What ends a conversation that stays: "ok done", "bye" or "that's all" said on its own, in English, Hindi or Hinglish. */

const ENDS = new Set([
  'bye',
  'byebye',
  'bye bye',
  'goodbye',
  'good bye',
  'done',
  'im done',
  'i am done',
  'we are done',
  'were done',
  'thats all',
  'that is all',
  'thatll be all',
  'that will be all',
  'nothing else',
  'stop listening',
  'go to sleep',
  'see you',
  'see you later',
  'bas',
  'bas ho gaya',
  'ho gaya',
  'bas itna hi',
  'itna hi',
  'aur kuch nahi',
  'alvida',
  'बाय',
  'बाय बाय',
  'बस',
  'बस हो गया',
  'हो गया',
  'बस इतना ही',
  'इतना ही',
  'और कुछ नहीं',
  'अलविदा',
]);

/** Words before and after a goodbye that change nothing of it. */
const BEFORE =
  /^(?:(?:ok|okay|alright|all right|cool|great|fine|thanks|thank you|hey|beekeeper|bee keeper|achha|accha|theek hai|thik hai|chalo|ठीक है|अच्छा|ओके|चलो) )+/;
const AFTER = /(?: (?:beekeeper|bee keeper|now|for now|thanks|thank you|ab|abhi|अब))+$/;

export function isGoodbye(text: string): boolean {
  // "Ho gaya?" asks whether something is done.
  if (/\?\s*$/.test(text)) return false;
  const said = text
    .toLowerCase()
    .replace(/[.,!।'’‘"“”-]/g, '')
    .replace(/\s+/g, ' ')
    .trim();
  return ENDS.has(said) || ENDS.has(said.replace(BEFORE, '').replace(AFTER, ''));
}
