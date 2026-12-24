/**
 * What the Rust app takes from the TypeScript so that the two cannot drift: who may call which channel, what each window is
 * given of the settings, and the settings' defaults. Written to JSON by generate.mjs; the native CI checks it is current.
 */
import { z } from 'zod';
import modelManifest from '../../src/shared/model-manifest.json';
import { allCommands, createCommandEngine } from '../../src/main/commands';
import { decideLaunch } from '../../src/main/commands/apps-web/open-app';
import { KNOWN_SITES } from '../../src/main/commands/apps-web/sites';
import { calculateCommand } from '../../src/main/commands/info/calculate';
import { convertCommand } from '../../src/main/commands/info/convert';
import { analyzeAudio } from '../../src/main/dictation/audio';
import { postProcess } from '../../src/main/dictation/postProcess';
import { keepsSaid } from '../../src/main/commands/lib/thisPc';
import { timeZonesByName } from '../../src/main/commands/lib/timezones';
import { BROWSERS, TERMINALS } from '../../src/shared/hive/tools/clipboard/transfer';
import { UNITS } from '../../src/main/commands/lib/units';
import type { AnyCommandModule, RunContext } from '../../src/main/commands/types';
import { kindOfCommand } from '../../src/main/hive/tools/effects';
import { lockedSettings } from '../../src/main/services/settingsStore';
import { buildSettingsView } from '../../src/main/settingsView';
import { splitForWhisper, trimSilence } from '../../src/main/speech/audio';
import { APP_ALIASES, normalizeAppName } from '../../src/main/system/appAliases';
import { isNoiseName, mergeApps } from '../../src/main/system/appIndex';
import { rankApps } from '../../src/main/system/appRanking';
import { builtinApps, presentBuiltinApps } from '../../src/main/system/builtinApps';
import {
  matchProcesses,
  NO_FORCE_PROCESSES,
  PROTECTED_PROCESSES,
} from '../../src/main/system/processes';
import type { InstalledApp } from '../../src/main/system/types';
import { ACTION_CATALOG } from '../../src/shared/guardian/actions';
import { BUILTIN_BLOCKED_APPS, isOffLimits } from '../../src/shared/guardian/policy';
import { asMatched, LETTER_FORMS } from '../../src/shared/guardian/text';
import { programsOf } from '../../src/main/system/appPrograms';
import { GUARD_RULES, GUARD_WINDOWS, MATCHED_TEXTS, RULE_NAMES } from './guardian-cases';
import phrases from './command-phrases.json';
import keepsPhrases from './keeps-phrases.json';
import { APP_CASE_APPS, APP_CASE_NAMES, APP_CASE_QUERIES } from './app-cases';
import { PROCESS_CASE_QUERIES, PROCESS_CASE_WINDOWS } from './process-cases';
import { CALC_SENTENCES, CALC_SOURCES, CONVERSIONS } from './calc-cases';
import { DICTATION_SENTENCES } from './dictation-cases';
import { secretCases } from './secret-cases';
import { sensitiveCases } from './sensitive-cases';
import { pinCases } from './pin-cases';
import { visionCases } from './vision-cases';
import { memoryCases } from './memory-cases';
import { maskCases } from './mask-cases';
import { translationCases } from './translation-cases';
import { fileCases } from './file-cases';
import { EVENT_CHANNELS, INVOKE_CHANNELS, keepsBacklog } from '../../src/shared/ipc/channels';
import { ACCENT_PRESETS } from '../../src/shared/appearance/accent';
import { HTTP_STATUSES, WINDOW_CODES, WINDOW_NAMES, WINDOW_WORDS } from '../../src/shared/failure';
import { parseStoredSettings, SettingsSchema } from '../../src/shared/settings';
import { KEYS_SAVED, SETTINGS_FIELDS } from '../../src/shared/settingsViews';
import {
  MAIN_ONLY_VALUES,
  refusedFields,
  SETTINGS_VALUES,
  SETTINGS_WRITES,
} from '../../src/shared/settingsWrites';
import type { WindowRole } from '../../src/shared/windows';
import { MAX_TRANSCRIBE_SECONDS } from '../../src/shared/ipc/areas/speech.contract';
import { SPEECH_PACKS } from '../../src/shared/speech/packs';
import { detectLanguage } from '../../src/shared/speech/text';
import { NATURAL_VOICES } from '../../src/shared/speech/voices';
import {
  ASSISTANT_BAR_WIDTH,
  ASSISTANT_BOTTOM_MARGIN,
  ASSISTANT_MAX_HEIGHT,
  ASSISTANT_WINDOW_PADDING,
} from '../../src/shared/windows';
import { STORED_SETTINGS } from './stored-settings';

/** Changes as a page, or a message made by hand, may send them. */
const REFUSED_CASES: [WindowRole, Record<string, unknown>][] = [
  ['onboarding', { guardian: { readOnly: false } }],
  ['onboarding', { ai: { localOnly: false } }],
  ['onboarding', { voice: { sttEngine: 'azure' } }],
  ['onboarding', { voice: { ttsEngine: 'elevenlabs', wakeWord: true } }],
  ['onboarding', { voice: { sttEngine: 'whisper', pushToTalk: true, wakePhrase: 'hi' } }],
  ['onboarding', { onboarding: { completed: true }, voice: { ttsEnabled: false } }],
  ['onboarding', { voice: null }],
  ['onboarding', { voice: ['wakeWord'] }],
  ['assistant', { voice: { wakeWord: true } }],
  ['settings', { guardian: { readOnly: true }, voice: { sttEngine: 'azure' } }],
  ['settings', { ai: { developerFolder: 'C:\\Projects\\app' } }],
  ['settings', { ai: { developerFolder: '' } }],
];

/**
 * The settings' schema, with what JSON Schema leaves out of zod: trims (made before the other checks), `/i`, `.catch`,
 * and the defaults that zod drops for a schema with a transform in it.
 */
const settingsSchema = z.toJSONSchema(SettingsSchema, {
  io: 'input',
  unrepresentable: 'any',
  override: ({ zodSchema, jsonSchema }) => {
    const marks = jsonSchema as Record<string, unknown>;
    const inner = zodSchema._zod.def as {
      type: string;
      catchValue?: (context: never) => unknown;
      defaultValue?: unknown;
    };
    if (inner.type === 'catch') marks['x-catch'] = inner.catchValue?.({} as never);
    if (inner.type === 'default') marks['default'] ??= inner.defaultValue;
    for (const check of zodSchema._zod.def.checks ?? []) {
      const def = check._zod.def as { tx?: (text: string) => unknown; pattern?: RegExp };
      if (def.tx?.(' x ') === 'x') marks['x-trim'] = true;
      if (def.pattern?.flags.includes('i')) marks['x-ignore-case'] = true;
    }
  },
});

/** What the app reads from each stored file: the sections that differ from the defaults. */
function settingsCases(): unknown[] {
  const defaults: Record<string, unknown> = SettingsSchema.parse({});
  return STORED_SETTINGS.map((stored) => {
    const read: Record<string, unknown> = parseStoredSettings(stored);
    const changed = Object.entries(read).filter(
      ([section, value]) => JSON.stringify(value) !== JSON.stringify(defaults[section]),
    );
    return { stored, read: Object.fromEntries(changed) };
  });
}

/** 2026-06-15 10:30 UTC, a Monday: the command cases are read then, in UTC (generate.mjs sets TZ). */
const NOW = Date.UTC(2026, 5, 15, 10, 30);

/** What the engine reads of each sentence, typed and (where that differs) heard, as [text, typed, heard?]. */
function commandCases(): unknown {
  const engine = createCommandEngine({ modules: allCommands });
  const sentences = [
    ...new Set([...allCommands.flatMap((command) => command.examples), ...phrases]),
  ].sort();
  const read = (text: string, heard: boolean): unknown => {
    const intent = engine.parse(text, { now: new Date(NOW), turns: [], heard });
    if (intent === null) return null;
    const { id } = intent.command;
    // Whether Guardian's read-only mode refuses it (`readOnlyRefusal`).
    const kind = kindOfCommand(id, intent.slots);
    const changes = !(
      kind === 'none' ||
      (kind !== null && ACTION_CATALOG[kind].risk === 'observe')
    );
    return [id, intent.slots, changes];
  };
  return {
    now: NOW,
    cases: sentences.map((text) => {
      const typed = read(text, false);
      const heard = read(text, true);
      return JSON.stringify(typed) === JSON.stringify(heard) ? [text, typed] : [text, typed, heard];
    }),
  };
}

/** Whether a request stays on this PC (`keepsSaid`), as the engine and the fallback read it. */
function keepsCases(): unknown[] {
  return keepsPhrases.map((phrase) => [phrase, keepsSaid(phrase)]);
}

/** The Windows built-ins: those that Windows lets a person take away are not listed where it has none of them. */
const present = await presentBuiltinApps({ exists: () => Promise.resolve(false) }, {});
const builtins = builtinApps().map(({ name, target }) => ({
  name,
  target,
  ...(present.some((app) => app.name === name) ? {} : { removable: true }),
}));

/** How a name finds an app, among the apps of a made-up PC: the ranking and what opening it comes to. */
function appCases(): unknown {
  const installed = mergeApps(
    builtinApps(),
    ...(['shortcut', 'uwp'] as const).map((kind) =>
      APP_CASE_APPS[kind].map(([name, target]): InstalledApp => ({
        name,
        key: normalizeAppName(name),
        kind,
        target,
      })),
    ),
  );
  return {
    apps: installed.map(({ name, kind, target, twin }) => [name, kind, target, twin === true]),
    keys: APP_CASE_NAMES.map((name) => [name, normalizeAppName(name), isNoiseName(name)]),
    queries: APP_CASE_QUERIES.map((query) => {
      const matches = rankApps(query, installed, 5);
      const decision = decideLaunch(query, matches);
      const chosen =
        decision.kind === 'launch'
          ? decision.match.app.key
          : decision.kind === 'site'
            ? decision.site.title
            : decision.kind === 'choose'
              ? decision.choices.map((match) => match.app.key)
              : null;
      return [query, matches.map((m) => [m.app.key, m.score]), decision.kind, chosen];
    }),
  };
}

/** Which running programs a name means, among the windows of a made-up PC. */
function processCases(): unknown {
  const windows = PROCESS_CASE_WINDOWS.map(([pid, name, title]) => ({ pid, name, title }));
  return {
    windows,
    queries: PROCESS_CASE_QUERIES.map((query) => {
      const { matches, protectedName } = matchProcesses(query, windows, 4242);
      return [query, matches.map((m) => m.pid), protectedName];
    }),
  };
}

/** Audio described by its stretches, `[seconds, amplitude]`, its samples alternating in sign, so the data stays small. */
function signal(stretches: [number, number][], rate: number): Float32Array {
  const samples: number[] = [];
  for (const [seconds, level] of stretches) {
    for (let n = Math.round(seconds * rate); n > 0; n -= 1) {
      samples.push(samples.length % 2 === 0 ? level : -level);
    }
  }
  return Float32Array.from(samples);
}

/** How the speech engine cuts and trims audio, and which language it takes a sentence for. */
function speechCases(): unknown {
  const long: [number, number][][] = [
    [[20, 0.3]],
    [
      [25, 0.3],
      [0.3, 0.001],
      [10, 0.3],
    ],
    [
      [23, 0.3],
      [0.2, 0.0005],
      [3, 0.2],
      [0.5, 0.01],
      [20, 0.3],
      [1, 0.001],
      [13, 0.3],
    ],
    // No quiet point: cut at the quietest of equals, which is the first.
    [[59, 0.3]],
  ];
  const quiet: [number, [number, number][]][] = [
    [
      44_100,
      [
        [0.5, 0.001],
        [1, 0.2],
        [0.7, 0.002],
      ],
    ],
    [16_000, [[1, 0]]],
    [16_000, [[0.02, 0.5]]],
    [
      24_000,
      [
        [0.01, 0.0041],
        [0.3, 0.0039],
        [0.01, 0.0041],
        [0.5, 0],
      ],
    ],
  ];
  return {
    split: long.map((stretches) => ({
      stretches,
      lengths: splitForWhisper(signal(stretches, 16_000)).map((chunk) => chunk.length),
    })),
    trim: quiet.map(([rate, stretches]) => {
      const kept = trimSilence(signal(stretches, rate), rate);
      return { rate, stretches, from: kept.byteOffset / 4, length: kept.length };
    }),
    languages: [
      'turn off the lights',
      'आज मौसम कैसा है',
      'आज का weather',
      'play कोई अच्छा song on youtube please',
      '१२३ 456',
      'ok। ।',
      '',
      'Über café',
    ].map((text) => [text, detectLanguage(text)]),
  };
}

/** What dictation makes of what Whisper heard, and of a recording. */
function dictationCases(): unknown {
  const clips = {
    loud: { durationMs: 3000, voicedMs: 2000, peakRms: 0.2 },
    short: { durationMs: 500, voicedMs: 200, peakRms: 0.2 },
    faint: { durationMs: 3000, voicedMs: 2000, peakRms: 0.001 },
  };
  const recordings: [number, number][][] = [
    [],
    [[1, 0]],
    [
      [1, 0.002],
      [0.6, 0.2],
      [0.3, 0.002],
      [0.4, 0.05],
    ],
    [
      [0.5, 0.008],
      [0.5, 0.02],
      [0.5, 0.03],
      [0.005, 0.5],
    ],
    [[0.03, 0.1]],
  ];
  return {
    clips,
    text: DICTATION_SENTENCES.map((raw) => [
      raw,
      postProcess(raw, { spokenPunctuation: true }),
      postProcess(raw, { spokenPunctuation: false }),
      ...Object.values(clips).map((audio) => postProcess(raw, { spokenPunctuation: true, audio })),
    ]),
    audio: recordings.map((stretches) => ({
      stretches,
      facts: analyzeAudio(signal(stretches, 16_000)),
    })),
  };
}

/** What the guardian's "never" rules are matched as, and which windows they hold for. */
function guardianCases(): unknown {
  const rules = GUARD_RULES.map((rule) => ({ ...rule }));
  return {
    matched: MATCHED_TEXTS.map((text) => [text, asMatched(text).toLowerCase()]),
    programs: RULE_NAMES.map((name) => [name, [...programsOf(name)].sort()]),
    rules,
    windows: GUARD_WINDOWS.map(([app, title, cut = false]) => [
      app,
      title,
      cut,
      isOffLimits({ appRules: rules }, { app, title, titleCut: cut }, programsOf),
    ]),
  };
}

/** What calculate and convert answer: their cards and words, to sentences and to slots given as they are. */
async function calcCases(): Promise<unknown> {
  const engine = createCommandEngine({ modules: allCommands });
  const context = { now: new Date(NOW), newId: () => 'id' } as RunContext;
  const answer = async (id: string, slots: unknown): Promise<unknown[]> => {
    const command: AnyCommandModule = id === 'calculate' ? calculateCommand : convertCommand;
    const { cards, speech } = await command.run(slots, context);
    return [id, slots, cards, speech];
  };
  // [command, slots] and, for calculate and convert, their cards and speech.
  const read = async (text: string, heard: boolean): Promise<unknown> => {
    const intent = engine.parse(text, { now: new Date(NOW), turns: [], heard });
    if (intent === null) return null;
    const { id } = intent.command;
    return id === 'calculate' || id === 'convert' ? answer(id, intent.slots) : [id, intent.slots];
  };
  return {
    now: NOW,
    sentences: await Promise.all(
      CALC_SENTENCES.map(async (text) => {
        const typed = await read(text, false);
        const heard = await read(text, true);
        return JSON.stringify(typed) === JSON.stringify(heard)
          ? [text, typed]
          : [text, typed, heard];
      }),
    ),
    slots: await Promise.all([
      ...CALC_SOURCES.map((source) => answer('calculate', { source })),
      // The value as text: not every long JSON number is read back to the last bit.
      ...CONVERSIONS.map(async ([value, from, to]) => {
        const [id, , cards, speech] = await answer('convert', { value, from, to });
        return [id, { value: String(value), from, to }, cards, speech];
      }),
    ]),
  };
}

// ---------------------------------------------------------------------------
// Hindi and Hinglish (commands/hindi of the Rust crate): the words of the app, and what it makes of utterances
// ---------------------------------------------------------------------------

import ts from 'typescript';
import { APPS } from '../../src/main/commands/hindi/apps';
import { endsWhatIsGoingOn } from '../../src/main/commands/hindi/ending';
import glossSource from '../../src/main/commands/hindi/gloss.ts?raw';
import { normalizeUtterance } from '../../src/main/commands/hindi/normalize';
import numbersSource from '../../src/main/commands/hindi/numbers.ts?raw';
import { PLACES } from '../../src/main/commands/hindi/places';
import { VOCABULARY } from '../../src/main/commands/hindi/vocabulary';
import { readExactly } from '../../src/main/commands/text';
import { HINGLISH_MARKERS } from '../../src/shared/assistant/hinglish';
import hindiPhrases from './hindi-phrases.json';

/** Tables that a module of the Hindi pipeline keeps to itself, read from the literals of its source. */
function tablesOf(source: string, names: readonly string[]): Record<string, unknown> {
  const file = ts.createSourceFile('table.ts', source, ts.ScriptTarget.Latest, true);
  const literal = (node: ts.Node): unknown => {
    if (ts.isStringLiteralLike(node)) return node.text;
    if (ts.isNumericLiteral(node)) return Number(node.text);
    if (ts.isPrefixUnaryExpression(node) && node.operator === ts.SyntaxKind.MinusToken) {
      return -Number(literal(node.operand));
    }
    if (ts.isArrayLiteralExpression(node)) return node.elements.map(literal);
    if (ts.isNewExpression(node) && node.arguments?.length === 1) {
      return literal(node.arguments[0] as ts.Expression);
    }
    if (ts.isObjectLiteralExpression(node)) {
      return Object.fromEntries(
        node.properties.map((property) => {
          if (!ts.isPropertyAssignment(property)) throw new Error(property.getText());
          return [(property.name as ts.Identifier).text, literal(property.initializer)];
        }),
      );
    }
    throw new Error(`not a literal table: ${node.getText()}`);
  };
  const declared = file.statements
    .filter(ts.isVariableStatement)
    .flatMap((statement) => [...statement.declarationList.declarations]);
  return Object.fromEntries(
    names.map((name) => {
      const value = declared.find((one) => one.name.getText() === name)?.initializer;
      if (value === undefined) throw new Error(`no table ${name}`);
      return [name, literal(value)];
    }),
  );
}

const NUMBER_TABLES = tablesOf(numbersSource, [
  'HINDI_WORDS',
  'SCALES',
  'ENGLISH_WORDS',
  'ENGLISH_SCALES',
  'FRACTIONS',
  'ROMAN_WORDS',
  'ROMAN_SCALES',
  'LATIN_ENGLISH',
  'LATIN_SCALES',
  'ROMAN_FRACTIONS',
]);

/** Each symbol's spellings as they are said. */
const SPELLINGS = new Map<string, string[]>();
for (const [symbol, list] of [...VOCABULARY, ...PLACES, ...APPS]) {
  const [sym = ''] = symbol.split('=');
  const said = list
    .split(/\s+/)
    .filter(Boolean)
    .map((spelling) => spelling.replace(/^!+/, '').replace(/_/g, ' '));
  SPELLINGS.set(sym, [...(SPELLINGS.get(sym) ?? []), ...said]);
}

/** A sentence that each spelling of a symbol is tried in ("%"), where "% करो" would say too little. */
const FRAMES: Record<string, string> = {
  APP: '% खोलो',
  APPW: 'क्रोम % बंद करो',
  CITY: '% का मौसम',
  UNIT: '5 % को मील में बदलो',
  OPEN: 'क्रोम %',
  OFF: 'क्रोम %',
  START: 'डार्क मोड %',
  SET: '5 मिनट का टाइमर %',
  PLAY: 'यूट्यूब पर गाने %',
  INC: 'आवाज़ %',
  DEC: 'ब्राइटनेस %',
  TELL: 'समय %',
  SEARCH: 'पायथन %',
  TIMER: '5 मिनट का % लगाओ',
  ALARM: 'कल सुबह 7 बजे का % लगाओ',
  REMINDER: 'मेरे % दिखाओ',
  NOTE: '% करो दूध लाना',
  NOTES: 'मेरे % दिखाओ',
  MIN: '5 % का टाइमर',
  HOUR: '2 % का टाइमर',
  SEC: '30 % का टाइमर',
  DAY: 'आज कौन सा %',
  DAYU: '2 % बाद याद दिलाना',
  WEEK: '2 % बाद मुझे बताने की याद दिलाना',
  DAYW: '% को बारिश होगी',
  BAJE: 'सात % का अलार्म',
  MORNING: '% 7 बजे अलार्म',
  NOON: '% 12 बजे अलार्म',
  EVENING: '% 6 बजे अलार्म',
  NIGHT: '% 12 बजे अलार्म',
  MIDNIGHT: '% का अलार्म',
  AMPM: '7 % अलार्म',
  TODAY: '% का मौसम',
  TOMORROW: '% बारिश होगी',
  DAYAFTER: '% का मौसम',
  WEEKEND: '% का मौसम',
  VOLUME: '% बढ़ाओ',
  SOUND: '% बंद करो',
  BRIGHT: '% कम करो',
  PC: '% बंद करो',
  SCREEN: '% लॉक करो',
  NUM: '% मिनट का टाइमर',
  DOT: 'गूगल % खोलो',
};

/** The words of the random sentences that no vocabulary lists. */
const SAID_NUMBERS = [
  '0 1 2 5 7 10 12 30 50 100 2.5 1,000 24 75',
  'एक दो तीन पाँच सात दस बारह बीस पचास सौ हज़ार लाख करोड़ डेढ़ ढाई आधा सवा पौने साढ़े',
  'वन टू फाइव ट्वेंटी ek do paanch das bees sau dedh sadhe one two five twenty hundred',
]
  .join(' ')
  .split(' ');
const FREE_WORDS = (
  'चाय दूध माँ मीटिंग गाने बिरयानी रेसिपी रोहतक बिल्ली फोन करने लाने दरवाज़ा पंखा serendipity ' +
  'lofi pasta mom meeting doodh edge browser ब्राउज़र qzq'
).split(' ');
const MARKS = ['+', '-', '*', '×', '/', '÷', '^', '=', '%', ',', '.', '?', '।', '"', '-', ':'];
const CLOCKS = [
  '7',
  '6',
  '12',
  '9',
  'सात',
  'साढ़े पाँच',
  'पौने आठ',
  'सवा दो',
  '7:30',
  '19:45',
  '0',
];

/** The symbols of each kind of request, and the words that go with any. */
const TOPICS = [
  'TIMER DUR SET START CANCEL DEL OFF STOPW LEFT HOWMUCH TIME TELL ALL MY KA W',
  'ALARM CLK WAKE SET CANCEL TELL WHEN ALL TODAY TOMORROW DUR',
  'REMINDER REMINDV YAAD DILA CLK DUR KA KO ME MY W DO GIVE TOMORROW TELL CANCEL',
  'NOTE NOTES DO WRITE SAVE KEEP YAAD DEL CANCEL TELL SEARCH ABOUT IN KA LAST ALL W BE',
  'VOLUME SOUND MUTE UNMUTE INC DEC NUM PERCENT SET THODA MAX MINW OFF START HOWMUCH WHAT TILL',
  'BRIGHT SCREEN INC DEC NUM PERCENT SET MAX MINW KA HOWMUCH TELL',
  'DARK LIGHTM MODE THEME START OFF CHANGE SET PLAY PUT',
  'SCREENSHOT SCREEN CAPTURE PHOTO TAKE KA',
  'LOCK PC SCREEN BE RECYCLE EMPTY DEL FROM ALL',
  'PC SHUTDOWN RESTART SLEEPM OFF AGAIN START PUT MODE IN BE NO',
  'DASHBOARD SETTINGS OPEN WIFI BLUETOOTH DISPLAY BRIGHT SOUND START TELL PLAY',
  'TIME BAJE DATE DAY CITY IN KA WHAT HOWMUCH WHICH TELL TODAY NOW W',
  'WEATHER RAIN SNOW HOT COLD TEMP UMBRELLA STORM SUNNY CLOUDY WINDY FORECAST CITY IN KA TODAY ' +
    'TOMORROW DAYAFTER DAYW WEEKEND NIGHT MORNING EVENING NOON WHAT HOW FUT W',
  'AND CITY IN KA WHAT HOW TOMORROW DAYAFTER DAYW WEEKEND NIGHT NOON',
  'BATTERY CHARGE HOWMUCH LEFT SET WHAT PERCENT PC',
  'PC CPU RAM DISK SPACE FREE LEFT USAGE INFO HOWMUCH TELL WHAT ABOUT START FROM WHEN DER TIME',
  'NUM PLUS NUM MINUS NUM TIMES DIV POWER PERCENT KA KO FROM IN AND SQRT CBRT SQUARE CUBE DEC',
  'NUM UNIT UNIT IN KO HOWMUCH CONVERT CHANGE FROM',
  'MEANING W KA WHAT TELL WORD',
  'HELP COMMANDS CAN WHAT YOU SAY I ME ALL',
  'CIRCLE CIRCLETOSEARCH SEARCH SCREEN THAT WHAT ON',
  'GREET BRIEFING DAY HOW MY TODAY TELL PLAY',
  'REPEAT AGAIN TELL SAY PLAY THAT WHAT YOU DICTATE VOICE TYPE WRITE I START MODE',
  'COPY ANSWER THAT KA LAST',
  'OPEN START PLAY GO ON KO APP APP APPW W DOT PHOTO IN CITY',
  'OFF APP APPW W KO BE',
  'SEARCH APP PLAY SET ON W ABOUT IN',
  'YES NO DEL ALL THAT NOTE DUR CLK FOR AFTER',
];
const STOPS = 'NEVERMIND STOPW OFF QUIET CANCEL THAT ME NOW KO GO NO YES DO FILLER BE HOTA W';
const COMMON = 'FILLER DO GIVE BE KA KO ME MY NOW THAT NO YES WHAT PAST FUT AND IN ON OFF'.split(
  ' ',
);

/** Numbers in [0, 1) that are the same at every run (mulberry32). */
function seeded(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let mixed = Math.imul(state ^ (state >>> 15), state | 1);
    mixed ^= mixed + Math.imul(mixed ^ (mixed >>> 7), mixed | 61);
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296;
  };
}

const VOWEL_SLIPS: Record<string, string> = Object.fromEntries(
  ['ीि', 'ूु', 'ेै', 'ोौ', 'ंँ'].flatMap(([a = '', b = '']) => [
    [a, b],
    [b, a],
  ]),
);

/** A spelling slip somewhere: a vowel written as another or a nukta left out, a letter dropped, doubled or swapped. */
function slipped(text: string, random: () => number): string {
  const letters = Array.from(text);
  const at = Math.floor(random() * letters.length);
  const letter = letters[at] ?? '';
  const other = letter === '\u093C' ? '' : VOWEL_SLIPS[letter];
  const kind = Math.floor(random() * 4);
  if (kind === 0 && other !== undefined) letters[at] = other;
  else if (kind === 1) letters.splice(at, 1);
  else if (kind === 2) letters.splice(at, 0, letter);
  else letters.splice(at, 2, ...letters.slice(at, at + 2).reverse());
  return letters.join('');
}

/** Sentences of random words of one kind of request each, some with a quoted word or a slip. */
function madeUp(topics: readonly string[], each: number): string[] {
  const random = seeded(2026);
  const pick = (list: readonly string[]): string =>
    list[Math.floor(random() * list.length)] as string;
  const word = (sym: string): string => {
    if (sym === 'NUM') return pick(SAID_NUMBERS);
    if (sym === 'W') return pick(FREE_WORDS);
    if (sym === 'DUR') {
      return `${pick(SAID_NUMBERS)} ${word(pick(['MIN', 'HOUR', 'SEC', 'DAY', 'WEEK']))}`;
    }
    if (sym === 'CLK') {
      const day = random() < 0.3 ? `${word(pick(['TODAY', 'TOMORROW']))} ` : '';
      const part = random() < 0.5 ? `${word(pick(['MORNING', 'NOON', 'EVENING', 'NIGHT']))} ` : '';
      const unit = random() < 0.85 ? ` ${word(random() < 0.8 ? 'BAJE' : 'AMPM')}` : '';
      return `${day}${part}${pick(CLOCKS)}${unit}`;
    }
    const spellings = SPELLINGS.get(sym);
    if (spellings === undefined) throw new Error(`no spelling of ${sym}`);
    return pick(spellings);
  };
  return topics.flatMap((topic) => {
    const symbols = topic.split(' ');
    return Array.from({ length: each }, () => {
      const words = Array.from({ length: 1 + Math.floor(random() * 6) }, () => {
        const roll = random();
        if (roll < 0.75) return word(pick(symbols));
        if (roll < 0.9) return word(pick(COMMON));
        if (roll < 0.96) return word(pick(['W', 'NUM', 'APP', 'CITY', 'UNIT']));
        return pick(MARKS);
      });
      if (random() < 0.05) {
        const at = Math.floor(random() * words.length);
        words[at] = `"${words[at]}"`;
      }
      const text = words.join(' ');
      return random() < 0.1 ? slipped(text, random) : text;
    });
  });
}

/** Every spelling of every symbol in a sentence of its own, apps also with a slip; the number words too. */
function framed(): string[] {
  const random = seeded(7);
  const words = [...SPELLINGS].flatMap(([sym, spellings]) =>
    spellings.flatMap((spelling) => {
      const frame = FRAMES[sym] ?? '% करो';
      const sentences = [frame.replace('%', spelling)];
      if (sym === 'APP') sentences.push(frame.replace('%', slipped(spelling, random)));
      return sentences;
    }),
  );
  const numbers = Object.values(NUMBER_TABLES).flatMap((table) =>
    (table as unknown[][]).flatMap((row) =>
      String(row.at(-1))
        .split(' ')
        .flatMap((spelling) => {
          const number = spelling.replace('*', '');
          return [`${number} मिनट का टाइमर लगाओ`, `साढ़े ${number} सौ गुणा ${number}`];
        }),
    ),
  );
  return [...words, ...numbers];
}

/** The longest utterance that is rewritten and longer ones, counted in UTF-16 units. */
const padded = (words: string, length: number, end = ''): string =>
  words + ' '.repeat(length - words.length - end.length) + end;
const BOUNDARIES = [
  padded('volume badha do', 400),
  padded('volume badha do', 401),
  padded('volume badha do', 401, '😀'),
  // Within the limit as said, over it once the quoted name is set aside.
  padded('5 मिनट का टाइमर', 400, '"a"'),
];

/** What `normalizeUtterance` makes of an utterance, typed and (where that differs) heard. */
function hindiCases(): unknown {
  const texts = [
    ...new Set([...hindiPhrases, ...BOUNDARIES, ...framed(), ...madeUp(TOPICS, 80), ...phrases]),
  ];
  const changed: [string, string][] = [];
  const unchanged: { en: string[]; hi: string[] } = { en: [], hi: [] };
  const heard: [string, [string, string, boolean]][] = [];
  for (const text of texts) {
    const typed = normalizeUtterance(text);
    if (typed.changed && typed.locale === 'hi') changed.push([text, typed.text]);
    else if (!typed.changed && typed.text === text) unchanged[typed.locale].push(text);
    else throw new Error(`neither rewritten nor left as it was: ${text}`);
    const exact = readExactly(true, () => normalizeUtterance(text));
    if (exact.text !== typed.text || exact.locale !== typed.locale) {
      heard.push([text, [exact.text, exact.locale, exact.changed]]);
    }
  }
  const endings = [...new Set([...hindiPhrases, ...madeUp([STOPS], 300)])];
  return {
    // Rewritten into English (locale "hi"), and returned as said, by locale.
    changed: Object.fromEntries(changed),
    unchanged,
    heard: Object.fromEntries(heard),
    // endsWhatIsGoingOn.
    endings: Object.fromEntries(endings.map((text) => [text, endsWhatIsGoingOn(text)])),
  };
}

/** The words of the Hindi pipeline. */
const HINDI_LEXICON = {
  markers: HINGLISH_MARKERS,
  vocabulary: VOCABULARY,
  places: PLACES,
  apps: APPS,
  numbers: NUMBER_TABLES,
  gloss: tablesOf(glossSource, ['GLOSS', 'ENGLISH_PASS', 'VALUE_SYMS']),
};

export default {
  channels: {
    invoke: INVOKE_CHANNELS,
    events: Object.fromEntries(
      Object.entries(EVENT_CHANNELS).map(([channel, roles]) => [
        channel,
        { roles, backlog: keepsBacklog(channel) },
      ]),
    ),
  },
  'settings-views': { fields: SETTINGS_FIELDS, keysSaved: KEYS_SAVED },
  // The key hints that the settings window is given where there are no keys (buildSettingsView).
  'settings-secrets': buildSettingsView(SettingsSchema.parse({}), { mask: () => null }).secrets,
  // What each window may change of the settings (settingsWrites.ts), with what it refuses of some changes.
  'settings-writes': {
    writes: SETTINGS_WRITES,
    values: SETTINGS_VALUES,
    mainOnly: MAIN_ONLY_VALUES,
    cases: REFUSED_CASES.map(([role, change]) => [role, change, refusedFields(role, change)]),
  },
  'settings-defaults': SettingsSchema.parse({}),
  // What stands for a settings file that another program holds.
  'settings-locked': lockedSettings(),
  'settings-schema': settingsSchema,
  'settings-cases': settingsCases(),
  // The words that a page may write into the log (failureFromWindow).
  failure: {
    names: [...WINDOW_NAMES],
    codes: [...WINDOW_CODES],
    statuses: [...HTTP_STATUSES],
    words: [...WINDOW_WORDS],
  },
  // The speech model of the wake word, which the Electron app downloads.
  'wake-model': modelManifest,
  // The catalog of the speech packs (where each comes from and what it needs on disk), the natural voices and the longest
  // recording taken.
  speech: {
    packs: SPEECH_PACKS,
    voices: NATURAL_VOICES.map(({ id, sid }) => ({ id, sid })),
    maxTranscribeSeconds: MAX_TRANSCRIBE_SECONDS,
  },
  'speech-cases': speechCases(),
  'dictation-cases': dictationCases(),
  // The letters that are matched as the letters they are forms of (asMatched), and the "never" rules' cases.
  'letter-forms': LETTER_FORMS,
  'guardian-cases': guardianCases(),
  'secret-cases': secretCases(),
  'sensitive-cases': sensitiveCases(),
  'pin-cases': pinCases(),
  'vision-cases': visionCases(),
  'memory-cases': memoryCases(),
  'mask-cases': maskCases(),
  'translation-cases': translationCases(),
  'file-cases': fileCases(),
  'command-registry': allCommands.map(
    ({ id, number, priority = 0, sendsWords = false, group, title, icon, examples }) => ({
      id,
      number,
      priority,
      sendsWords,
      group,
      title,
      icon,
      // What "what can you do" shows of it.
      examples: examples.slice(0, 3),
    }),
  ),
  'command-cases': commandCases(),
  'keeps-cases': keepsCases(),
  // The places that "what time is it in ..." knows.
  'time-zones': timeZonesByName(),
  'app-aliases': APP_ALIASES,
  'known-sites': KNOWN_SITES,
  'builtin-apps': builtins,
  'app-cases': appCases(),
  processes: {
    protected: [...PROTECTED_PROCESSES],
    noForce: [...NO_FORCE_PROCESSES],
    blocked: [...BUILTIN_BLOCKED_APPS],
    // `HOLDS_MANY` of processes.ts, which it does not export.
    holdsMany: [...TERMINALS, ...BROWSERS, 'openconsole', 'explorer'],
  },
  'process-cases': processCases(),
  // The units of convert, which the Rust app reads from here.
  units: UNITS,
  'calc-cases': await calcCases(),
  appearance: {
    accents: Object.fromEntries(Object.entries(ACCENT_PRESETS).map(([id, a]) => [id, a.hex])),
    assistant: {
      width: ASSISTANT_BAR_WIDTH,
      padding: ASSISTANT_WINDOW_PADDING,
      maxHeight: ASSISTANT_MAX_HEIGHT,
      bottomMargin: ASSISTANT_BOTTOM_MARGIN,
    },
  },
  'hindi-lexicon': HINDI_LEXICON,
  'hindi-cases': hindiCases(),
};
