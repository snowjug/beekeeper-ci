import { describe, expect, it } from 'vitest';
import { normalizeUtterance } from '@main/commands/hindi';
import { understand } from './support';

/** Greetings, "say that again" and dictation: Hindi in, the exact English the commands know out. */
describe('briefing, repeat and dictation', () => {
  it.each([
    ['सुप्रभात', 'good morning', 'briefing'],
    ['गुड मॉर्निंग', 'good morning', 'briefing'],
    ['आज का दिन कैसा है', 'what does my day look like', 'briefing'],
    ['आज का दिन कैसा रहेगा', 'what does my day look like', 'briefing'],
    ['मेरा दिन कैसा रहेगा', 'what does my day look like', 'briefing'],
    ['फिर से बोलो', 'repeat that', 'repeat'],
    ['दोबारा बोलो', 'repeat that', 'repeat'],
    ['फिर से कहो', 'repeat that', 'repeat'],
    ['इसे दोहराओ', 'repeat that', 'repeat'],
    ['क्या कहा तुमने', 'what did you say', 'repeat'],
    ['डिक्टेशन शुरू करो', 'start dictation', 'dictate'],
    ['बोलकर टाइप करो', 'start dictation', 'dictate'],
    ['मैं जो बोलूँ वो टाइप करो', 'type what i say', 'dictate'],
    ['वॉइस टाइपिंग चालू करो', 'voice typing', 'dictate'],
  ])('%s -> %s', (hindi, english, command) => {
    const { spoken, intent } = understand(hindi);
    expect(spoken.text).toBe(english);
    expect(spoken.locale).toBe('hi');
    expect(intent?.command.id).toBe(command);
  });

  it.each([
    'good morning',
    'Good morning!',
    'brief me',
    'what does my day look like',
    'repeat that',
    'say that again',
    'what did you say',
    'pardon',
    'start dictation',
    'dictate',
    'voice typing',
    'type what I say',
  ])('%s is English and is left alone', (english) => {
    expect(normalizeUtterance(english)).toStrictEqual({
      text: english,
      locale: 'en',
      changed: false,
      original: english,
    });
    expect(understand(english).intent).not.toBeNull();
  });
});

describe('media and pointing words', () => {
  it.each([
    ['गाना रोको', 'pause', 'media'],
    ['gaana pause karo', 'pause', 'media'],
    ['agla gaana lagao', 'next song', 'media'],
    ['पिछला गाना', 'previous song', 'media'],
    ['ruk jao', 'stop', 'stop'],
    ['wahi youtube pe chalao', 'open youtube', 'open-app'],
    ['वही यूट्यूब पर चलाओ', 'open youtube', 'open-app'],
    // Media words are names where something is opened.
    ['music kholo', 'open music', 'open-app'],
    ['music खोलो', 'open music', 'open-app'],
    ['म्यूजिक रोको', 'pause', 'media'],
    ['next gaana', 'next song', 'media'],
    ['gaana kholo', 'open gaana', 'open-app'],
    ['गाना खोलो', 'open gana', 'open-app'],
    ['gaana band karo', 'close gaana', 'close-app'],
    ['music band karo', 'close music', 'close-app'],
    ['video kholo', 'open video', 'open-app'],
    ['gaana roko', 'pause', 'media'],
  ])('%s -> %s', (hindi, english, command) => {
    const { spoken, intent } = understand(hindi);
    expect(spoken.text).toBe(english);
    expect(intent?.command.id).toBe(command);
  });

  it.each(['latest gaane chalao', 'गाना चल रहा है'])('%s does not skip or go back', (hindi) => {
    expect(understand(hindi).intent?.command.id).not.toBe('media');
  });

  it('takes "das" with no unit after it for English', () => {
    expect(normalizeUtterance('search for das kapital').locale).toBe('en');
  });
});

describe('a phrase with no Hindi marker, with politeness or the wake words around it', () => {
  it.each([
    ['please ruk jao', 'stop', 'stop'],
    ['Hey Beekeeper, ruk jao', 'stop', 'stop'],
    ['ruk jao please', 'stop', 'stop'],
    ['ruk jao, yaar', 'stop', 'stop'],
    ['can you ruk jao', 'stop', 'stop'],
    ['just next gaana', 'next song', 'media'],
    ['please next gaana', 'next song', 'media'],
    ['previous gaana please', 'previous song', 'media'],
    ['please notepad par jao', 'open notepad', 'open-app'],
  ])('%s -> %s', (hindi, english, command) => {
    const { spoken, intent } = understand(hindi);
    expect(spoken.text).toBe(english);
    expect(intent?.command.id).toBe(command);
  });

  it('takes a lone "ruk" for no stop, politely said or not', () => {
    expect(understand('please ruk').intent?.command.id).not.toBe('stop');
  });
});
