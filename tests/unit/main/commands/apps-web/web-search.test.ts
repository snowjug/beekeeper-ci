import { describe, expect, it } from 'vitest';
import { webSearchCommand } from '@main/commands/apps-web/web-search';
import { createHarness, match, runCommand, scoreOf, slotsOf } from './support';

describe('web-search matching', () => {
  it.each(webSearchCommand.examples)('matches its own example "%s"', (example) => {
    expect(match(webSearchCommand, example)).not.toBeNull();
  });

  it.each([
    ['search for cats', 'bing', 'cats'],
    ['google best pizza', 'google', 'best pizza'],
    ['bing weather paris', 'bing', 'weather paris'],
    ['search the web for rust tutorials', 'bing', 'rust tutorials'],
    ['look up electron docs', 'bing', 'electron docs'],
    ['search bing for x', 'bing', 'x'],
    ['search google for typescript generics', 'google', 'typescript generics'],
    ['google search for cats', 'google', 'cats'],
    ['google for cats', 'google', 'cats'],
    ['bing how tall is mount everest', 'bing', 'how tall is mount everest'],
    ['search online for cheap flights', 'bing', 'cheap flights'],
    ['search the internet for cat memes', 'bing', 'cat memes'],
    ['web search for node versions', 'bing', 'node versions'],
    ['do a web search for rust', 'bing', 'rust'],
    ['lookup electron docs', 'bing', 'electron docs'],
    ['search about the moon landing', 'bing', 'the moon landing'],
    ['search for cats on google', 'google', 'cats'],
    ['search for cats on bing', 'bing', 'cats'],
    ['find cats on google', 'google', 'cats'],
    ['look up rust on the web', 'bing', 'rust'],
    ['look up rust online', 'bing', 'rust'],
    ['search cats', 'bing', 'cats'],
    ['Hey Beekeeper, please google Best Pizza', 'google', 'best pizza'],
    ['open google and search for cats', 'google', 'cats'],
    [
      'open google and search for hotels and check availability',
      'google',
      'hotels and check availability',
    ],
    [
      'open google and search for how to open and close files',
      'google',
      'how to open and close files',
    ],
    [
      'open google and search for flats and close to the station',
      'google',
      'flats and close to the station',
    ],
    [
      'open google and search for how to quit smoking and kill cravings',
      'google',
      'how to quit smoking and kill cravings',
    ],
    [
      'open google and search for songs and remind me of summer',
      'google',
      'songs and remind me of summer',
    ],
    [
      'open google and search for how to open and close notepad',
      'google',
      'how to open and close notepad',
    ],
    [
      'open google and search for shops that open late and close early',
      'google',
      'shops that open late and close early',
    ],
  ])('"%s" searches %s for "%s"', (text, engine, query) => {
    expect(slotsOf(webSearchCommand, text)).toEqual({ engine, query });
  });

  it.each([
    ['open chrome and search cats', 'google', 'cats', 'chrome'],
    ['open chrome browser and search cats', 'google', 'cats', 'chrome'],
    ['open edge and look up cats', 'bing', 'cats', 'edge'],
    ['open my browser and search for cats', 'bing', 'cats', 'mine'],
    ['open chrome and search for cats on bing', 'bing', 'cats', 'chrome'],
    ['open brave and search for cats', 'google', 'cats', 'brave'],
    ['search for cats in brave browser', 'bing', 'cats', 'brave'],
    ['search on chrome for cats', 'bing', 'cats', 'chrome'],
    ['google best pizza in firefox', 'google', 'best pizza', 'firefox'],
    ['search for cats on google in edge', 'google', 'cats', 'edge'],
    ['search for dark mode wallpapers in brave', 'bing', 'dark mode wallpapers', 'brave'],
    ['search for how to bake bread in brave', 'bing', 'how to bake bread', 'brave'],
    ['search for how to tie a tie using brave browser', 'bing', 'how to tie a tie', 'brave'],
    ['search for hair extensions in brave', 'bing', 'hair extensions', 'brave'],
    ['search for plane crash in chrome', 'bing', 'plane crash', 'chrome'],
    ['search for the recipe in my edge', 'bing', 'the recipe', 'edge'],
    // Topics that are a browser's too are no browser's help with nothing done to them.
    ['search for chocolate chip cookies in brave', 'bing', 'chocolate chip cookies', 'brave'],
    ['search for javascript tutorials using brave', 'bing', 'javascript tutorials', 'brave'],
    [
      'search for cache oblivious algorithms in firefox',
      'bing',
      'cache oblivious algorithms',
      'firefox',
    ],
  ])('"%s" searches %s for "%s" in %s', (text, engine, query, browser) => {
    expect(slotsOf(webSearchCommand, text)).toEqual({ engine, query, browser });
  });

  it.each([
    ['search for how to clear cache in chrome', 'how to clear cache in chrome'],
    ['search for ublock extensions in firefox', 'ublock extensions in firefox'],
    ['search for why i feel on edge', 'why i feel on edge'],
    ['search for films set on the edge', 'films set on the edge'],
    ['search for the best phones with a curved edge', 'the best phones with a curved edge'],
    ['search for where cookies are stored in chrome', 'where cookies are stored in chrome'],
    // What is done only in a browser, and how many tabs it takes.
    ['search for how to pin tabs in chrome', 'how to pin tabs in chrome'],
    ['search for how to export cookies in firefox', 'how to export cookies in firefox'],
    ['search for maximum number of tabs in chrome', 'maximum number of tabs in chrome'],
    ['search for how to inspect javascript in firefox', 'how to inspect javascript in firefox'],
  ])('takes no browser from "%s", which only speaks of one', (text, query) => {
    expect(slotsOf(webSearchCommand, text)).toEqual({ engine: 'bing', query });
  });

  it.each([
    ['open amazon prime in brave', 'amazon prime', 'brave'],
    ['open whatsapp in chrome browser', 'whatsapp', 'chrome'],
    ['open brave and go to my college portal', null, null],
    ['open a new tab in chrome', null, null],
    ['open my bank statement in edge', null, null],
    ['open report.pdf in edge', null, null],
    ['open that in chrome', null, null],
    ['open the door in the browser', null, null],
    ['open "my statement.pdf" in brave', null, null],
    ["open 'report.docx' in chrome", null, null],
    ['open the "budget" file in edge', null, null],
    ['open google and go to youtube', null, null],
    ['open ".gitignore" in brave', null, null],
    ['open "project.code-workspace" in brave', null, null],
    ['open "report.सारांश" in brave', null, null],
    ['open "report.2026-budget" in brave', null, null],
  ])('searches for what "%s" names', (text, query, browser) => {
    expect(slotsOf(webSearchCommand, text)).toEqual(
      query === null ? null : { engine: 'bing', query, browser },
    );
  });

  it('is surest when the engine is named', () => {
    expect(scoreOf(webSearchCommand, 'google cats')).toBe(0.95);
    expect(scoreOf(webSearchCommand, 'search bing for cats')).toBe(0.95);
    expect(scoreOf(webSearchCommand, 'search for cats')).toBe(0.9);
    expect(scoreOf(webSearchCommand, 'look up cats')).toBe(0.85);
  });

  it('takes a quoted title that looks like two sentences', () => {
    expect(match(webSearchCommand, 'open google and search for "mr. show"')).not.toBeNull();
  });

  it('forgives a typo in the verb with less confidence', () => {
    expect(slotsOf(webSearchCommand, 'serach for cats')).toEqual({ engine: 'bing', query: 'cats' });
    expect(scoreOf(webSearchCommand, 'serach for cats')).toBe(0.8);
  });

  it('leaves definitions to the define command', () => {
    expect(scoreOf(webSearchCommand, 'look up the meaning of serendipity')).toBe(0.55);
    expect(scoreOf(webSearchCommand, 'search for the definition of serendipity')).toBe(0.55);
  });

  it.each([
    'search',
    'search for',
    'google',
    'bing',
    'look up',
    'search the web',
    'search online',
    'search bing',
    'what is the weather',
    'define serendipity',
    'what time is it',
    'find my keys',
    'find the file',
    'search youtube for cats',
    'search on youtube for cats',
    'search for cats on youtube',
    'look up lofi on youtube',
    'search this',
    'search it',
    'search my screen',
    'search my notes for milk',
    'search notes',
    'search the history',
    'circle to search',
    'research the topic',
    'play some jazz',
    'open google.com',
    'open google and search for cats. email them to sam',
    'open google and search for cats then close chrome',
    'open chrome and search for cats on youtube',
    'open bing and search for cats on youtube',
    'take me to chrome and search cats on youtube',
    'open google and search for cats and close chrome',
    'open google and search for cats and close discord',
    'open google and search for cats and close visual studio code',
    'open google and search for cats and set a five minute timer',
    'open google and search for cats and remind me to stretch in ten minutes',
    'open google and search for cats and share my documents',
    'open google and search for how to bake bread and close discord',
  ])('does not claim "%s"', (text) => {
    expect(match(webSearchCommand, text)).toBeNull();
  });
});

describe('web-search run', () => {
  it('opens the engine in the browser and shows a search card', async () => {
    const harness = createHarness();
    const result = await runCommand(
      webSearchCommand,
      { engine: 'bing', query: 'rust tutorials' },
      harness,
    );

    const url = 'https://www.bing.com/search?q=rust%20tutorials';
    expect(harness.ui.openExternal).toHaveBeenCalledWith(url);
    expect(result.cards).toHaveLength(1);
    expect(result.cards[0]).toMatchObject({
      kind: 'search',
      engine: 'bing',
      query: 'rust tutorials',
      url,
      openUrl: url,
      copyText: 'rust tutorials',
    });
    expect(result.speech).toBe('Searching Bing for rust tutorials.');
    expect(result.autoCloseMs).toBe(3000);
  });

  it('encodes special characters and uses Google when asked', async () => {
    const harness = createHarness();
    await runCommand(webSearchCommand, { engine: 'google', query: 'c++ & "rust"?' }, harness);
    expect(harness.ui.openExternal).toHaveBeenCalledWith(
      'https://www.google.com/search?q=c%2B%2B%20%26%20%22rust%22%3F',
    );
  });

  it('shortens long queries when speaking', async () => {
    const harness = createHarness();
    const query = 'a'.repeat(120);
    const result = await runCommand(webSearchCommand, { engine: 'bing', query }, harness);
    expect(result.speech).toBe(`Searching Bing for ${'a'.repeat(80)}….`);
  });

  it.each([
    ['returns false', false],
    ['throws', () => Promise.reject(new Error('no browser'))],
  ] as const)('keeps the card and explains when the browser %s', async (_label, openExternal) => {
    const harness = createHarness({ openExternal });
    const result = await runCommand(webSearchCommand, { engine: 'google', query: 'cats' }, harness);
    expect(result.cards).toHaveLength(2);
    expect(result.cards[0]).toMatchObject({ kind: 'search', engine: 'google' });
    expect(result.cards[1]).toMatchObject({ kind: 'status', tone: 'error' });
    expect(result.speech).toBe("Sorry, I couldn't open your browser.");
  });
});
