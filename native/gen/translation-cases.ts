// The rules of the translation in place (src/main/circle/translation.ts), for the Rust port
// (crates/beekeeper-core/src/translation.rs): what is asked, what is held back, what was read and what a reply gives.
import {
  isReadFrom,
  parseTranslations,
  secretsOfPieces,
  secretsOfReading,
  sensitivePieces,
  translationMessages,
  wordsByLine,
} from '../../src/main/circle/translation';
import { segmentsOf } from '../../src/renderer/circle/translate/segments';
import { TRANSLATE_CODES, withinTranslateLimits } from '../../src/shared/circle/translate';
import type { OcrLineDto } from '../../src/shared/ipc/types';

/** A seeded generator, so that the cases are the same on every run. */
function randomOf(seed: number) {
  let state = seed >>> 0;
  const next = (): number => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  const int = (from: number, to: number): number => from + Math.floor(next() * (to - from + 1));
  const pick = <T>(list: readonly T[]): T => list[int(0, list.length - 1)]!;
  const chance = (p = 0.5): boolean => next() < p;
  const many = <T>(from: number, to: number, make: (index: number) => T): T[] =>
    Array.from({ length: int(from, to) }, (_, index) => make(index));
  return { int, pick, chance, many };
}

type Cell = [x: number, text: string];

/** A line that was read, with each word at its own place; [y, height] where a word is not at the line's. */
function row(y: number, ...cells: Cell[]): OcrLineDto {
  const words = cells.map(([x, text]) => ({
    text,
    confidence: 1,
    bbox: { x, y, width: text.length * 8, height: 16 },
  }));
  return lineOf(words);
}

function lineOf(words: OcrLineDto['words']): OcrLineDto {
  const text = words.map((word) => word.text).join(' ');
  return { text, confidence: 1, bbox: { x: 0, y: 0, width: 600, height: 16 }, words };
}

/** A reading as the Rust test reads it: the words of each line, [text, x, y, width, height]. */
const compact = (lines: readonly OcrLineDto[]) =>
  lines.map((line) =>
    line.words.map((word) => [
      word.text,
      word.bbox.x,
      word.bbox.y,
      word.bbox.width,
      word.bbox.height,
    ]),
  );

const BEGIN = `-----BEGIN PRIVATE ${'KEY'}-----`;
const END = `-----END PRIVATE ${'KEY'}-----`;
const API_KEY = `sk-${'a1B2c3D4'.repeat(5)}`;

const VOCABULARY = [
  'Open',
  'Save',
  'Help',
  'Name',
  'Password:',
  'hunter2!x9',
  'Winter2024!',
  'token',
  API_KEY,
  'Card:',
  '4111',
  '1111',
  'Flat',
  '2345',
  '6789',
  '0123',
  'CVV',
  '123',
  'PIN',
  '42',
  'e-mail',
  'trans-',
  'lation',
  'correct-',
  'horse',
  'a-b',
  'A-7',
  '-',
  '–',
  'é',
  'पासवर्ड:',
  'key',
  '=',
  '"secret"',
  '(x)',
  'the',
  'of',
];

function readingCases() {
  const fixed: OcrLineDto[][] = [
    [row(0, [0, 'Name']), row(22, [0, 'Password:']), row(44, [0, 'hunter2!x9'])],
    [
      row(0, [0, 'Sign'], [50, 'in'], [80, 'to'], [110, 'your'], [160, 'account'], [500, 'help?']),
      row(22, [0, 'Password:'], [200, 'hunter2!x9']),
    ],
    [
      row(0, [0, 'Username:']),
      row(30, [0, 'Password:']),
      row(1, [200, 'alice']),
      row(31, [200, 'hunter2!x9']),
    ],
    [row(0, [0, BEGIN]), row(22, [0, 'MIIEvQIBADANBgkqhkiG9w0BAQEFAAS']), row(44, [0, END])],
    [row(0, [0, 'Card:'], [60, '4111'], [100, '1111'], [140, '1111'], [180, '1111'])],
    [row(0, [0, 'Flat'], [40, '12']), row(20, [0, '2345'], [40, '6789']), row(40, [0, '0123'])],
    [row(0, [0, 'API'], [30, 'key']), row(20, [0, API_KEY])],
    [],
    [lineOf([])],
  ];
  const random = randomOf(29);
  const made = Array.from({ length: 150 }, () =>
    random.many(1, 6, (index) => {
      let x = random.int(0, 40);
      const y = index * 20 + random.int(-6, 6);
      const words = random.many(1, 6, () => {
        const text = random.pick(VOCABULARY);
        const height = random.pick([10, 16, 16, 24]);
        const bbox = { x, y: y + random.int(-4, 4), width: text.length * 8, height };
        x += bbox.width + random.int(4, 60);
        return { text, confidence: 1, bbox };
      });
      return lineOf(words);
    }),
  );
  return [...fixed, ...made].map((lines) => ({
    lines: compact(lines),
    secrets: secretsOfReading(lines),
    byLine: wordsByLine(lines),
  }));
}

function piecesCases() {
  const fixed: string[][] = [
    ['password:', 'Winter2024!'],
    ['Card', '4111', '1111', '1111', '1111'],
    ['Flat 12', '2345 6789', '0123'],
    ['API key', API_KEY],
    ['Save'],
    [],
  ];
  const random = randomOf(41);
  const made = Array.from({ length: 150 }, () =>
    random.many(1, 6, () => random.many(1, 4, () => random.pick(VOCABULARY)).join(' ')),
  );
  return [...fixed, ...made].map((pieces) => ({ pieces, secrets: secretsOfPieces(pieces) }));
}

interface Held {
  pieces: string[];
  secrets: string[];
  read: string[];
}

function heldCases() {
  const fixed: Held[] = [];
  const add = (pieces: string[], secrets: string[] = [], read: string[] = []) =>
    fixed.push({ pieces, secrets, read });
  add(['Card: 4111 1111 1111 1111', 'Save', `token ${API_KEY}`]);
  add(['password: Winter2024!', 'the Winter2024! sale']);
  add(
    [
      'This word is antidisestablishmentarianism',
      'Log in (hunter2!x9).',
      'Room 421',
      'Open the file',
    ],
    ['antidisestablish-', 'hunter2!x9', '42'],
  );
  for (const [secret, piece] of [
    ['abc-', 'This word is abcfghijk'],
    ['123', 'Code (123).'],
    ['"hunter2!x9"', 'Log in hunter2!x9'],
    ['Winter2024!', 'Is it Winter2024?'],
    ['ab-', 'This word is abcd'],
    ['"ab-"', 'It is abcd'],
    ['ab-', 'Say "abcd".'],
    ['"ab-', 'Log in "abcd"'],
    ['(ab-', 'Code (abcd)'],
    ['correct-horse', 'Say correcthorse now'],
    ['Correct-Horse', 'Say Correct- Horse now'],
    ['42', 'Room (42)'],
    ['123', 'CVV123'],
    ['ab😀cd', 'x ab😀cdy'],
  ] as const) {
    add([piece, 'Open the file'], [secret]);
  }
  for (const pieces of [
    ['correct-', 'horse'],
    ['Open', 'cor', 'rect-ho', 'rse here', 'Save'],
    ['Open', 'correct-horse', 'Save'],
    ['correct-', 'Help', 'horse'],
    ['cor', 'Help', 'rect-ho', 'Other', 'rse'],
    ['horse', 'Help', 'correct-'],
    ['Say correct–horse', 'Save'],
    ['correct- Help', 'horse'],
    ['correct-', 'Open horse'],
    ['horsecorrect', 'Save'],
    ['correct', 'Help', 'ahorse', 'horsx', 'Save'],
  ]) {
    add(pieces, ['correct-horse']);
  }
  add(['test', 'Save'], ['test-test']);
  add(['test-', 'test'], ['test-test']);
  add(['test-test', 'Save'], ['test-test']);
  add(['test-', 'go'], ['test-test-go']);
  add(['a-', 'Save'], ['a-a']);
  add(
    Array.from({ length: 60 }, () => 'a aa aaa a aa a'),
    ['a'.repeat(40)],
  );
  add(['a', 'b', 'Open'], ['a-b'], ['-']);
  add(['hunter2', 'x9', 'Open'], ['hunter2!x9'], ['!']);
  add(['abc', 'def', 'Open'], ['abc123def'], ['123']);
  add(['A-', 'Open'], ['A-7'], ['7']);
  add(['a', 'Open'], ['7-a'], ['7-']);
  add(['A', 'Open'], ['A-7'], ['-', '7']);
  add(['Wint', 'Open'], ['Winter2024!'], ['Wint', 'er2024!', 'Open']);
  add(['a- 1', 'b', 'Open'], ['a-1-1-b'], ['a-', '1', 'b', 'Open']);
  for (const [secret, pieces] of [
    ['a-b', ['This word is ab', 'Save']],
    ['A-7', ['Say A- 7 now', 'Save']],
    ['a-b', ['Say a-', 'b now', 'Save']],
    ['a-b', ['Code (a-b)', 'Save']],
    ['a-b', ['a-', 'Help', 'b']],
    ['a-b', ['(a-', 'Help', 'b)']],
    ['A-7', ['7 now', 'Help', 'A-']],
    ['a-b', ['b', 'Help', 'a-']],
    ['A-7', ['Say A-', 'Help', '7']],
    ['a-b', ['This word is a - b', 'Save']],
    ['a-b', ['Say a -b', 'Save']],
    ['A-7', ['Say A - 7', 'Save']],
    ['a-b', ['a -', 'Help', 'b']],
    ['a-b', ['a', '-b', 'Help']],
    ['a-b', ['a', '-', 'b', 'Help']],
    ['a-b', ['Say a–b', 'Save']],
    ['a-b', ['a—', 'Help', 'b']],
    ['a-b', ['a −', 'Help', 'b']],
    ['a-b', ['See -a-', 'b', 'Open']],
    ['a-b', ['a', '- b', 'Open']],
    ['a-b', ['(a -)', 'b', 'Open']],
    ['a-b', ['a', '(- b)', 'Open']],
    ['a-b', ['(a ) -', 'b', 'Open']],
    ['a-b', ['a', '- ) b', 'Open']],
    ['a-b', ['a Help -', 'b', 'Open']],
    ['a-b', ['Home - Page', 'a', 'b']],
    ['a-b', ['a', 'Help', 'b']],
    ['a-b', ['Open about', 'Save']],
  ] as const) {
    add([...pieces], [secret]);
  }
  add(['(correct-)', '(horse-)', '(battery)', 'Open'], ['correct-horse-battery']);
  add(
    ['This word is testgo', 'Open'],
    ['test-test-go'],
    ['This', 'word', 'is', 'test-', 'go', 'Open'],
  );
  for (const [secret, pieces, lines] of [
    [
      'correct-horse',
      ['See correct', 'Please save the xyhorse'],
      [['See', 'correct'], ['Please', 'save', 'the', 'xyh-'], ['orse'], ['xy-', 'horse']],
    ],
    [
      'a-b',
      ['Please save this amore', 'Say b-'],
      [['Please', 'save', 'this', 'a-'], ['more'], ['Say', 'b-']],
    ],
    [
      'correct-horse',
      ['Please save the correct', 'horse'],
      [['Please', 'save', 'the', 'corr-'], ['ect'], ['horse']],
    ],
    [
      'a-b',
      ['This word is pa -', 'b', 'Open'],
      [['This', 'word', 'is', 'p-'], ['a', '-'], ['b'], ['Open']],
    ],
    ['a-a', ['This word is px.a-', 'Open'], [['This', 'word', 'is', 'p-'], ['x.a-'], ['Open']]],
  ] as const) {
    add([...pieces], [secret], lines.flat());
  }
  add(['password: Winter2024! or Winter2024! again']);
  add([BEGIN, 'MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQ', END, 'Close']);
  add(['File', 'Open recent', 'Meeting at 10:30 on 4 May']);

  // Like the property test of the Electron app: a value broken in any way, marks around its parts, other lines around it.
  const random = randomOf(7);
  const made: Held[] = [];
  for (let run = 0; run < 700; run += 1) {
    const value = random.pick(['a-b', 'A-7', 'correct-horse', 'Winter2024!', 'hunter2!x9']);
    const short = value.length === 3;
    const end = value.replace(/[^\p{L}\p{N}]+$/u, '').length;
    const at = short ? 1 : random.int(1, end - 1);
    const again = !short && at < end - 1 && random.chance(0.3) ? random.int(at + 1, end - 1) : null;
    const dash = random.pick(['-', '–', '—', '−']);
    const marks = [
      [dash, '', ''],
      [` ${dash}`, '', ''],
      [` ) ${dash}`, '', ''],
      [`${dash})`, '', ''],
      ['', dash, ''],
      ['', `${dash} `, ''],
      ['', `(${dash}`, ''],
      ['', '', dash],
      ['', '', `) ${dash}`],
      ['', '', ''],
    ];
    const [after, before, own] = random.pick(marks) as [string, string, string];
    const open = () => random.pick(['', '(', '"', '[']);
    const close = () => random.pick(['', ')', '"', ']', '.', ',']);
    const slices = short
      ? [value.slice(0, at), value.slice(at + 1)]
      : again === null
        ? [value.slice(0, at), value.slice(at)]
        : [value.slice(0, at), value.slice(at, again), value.slice(again)];
    const written = slices.map((slice, index) => {
      if (index === 0) return `${open()}${slice}${after}`;
      return index === slices.length - 1
        ? `${before}${slice}${close()}`
        : `${open()}${slice}${close()}`;
    });
    const parts = written.map((part) => random.pick([part, `Say ${part}`, `${part} now`]));
    const texts = [...parts, random.pick(['Open', 'Save', 'Help']), ...(own ? [own] : [])];
    if (random.chance()) texts.reverse();
    const lines = new Map(texts.map((text) => [text, [text]]));
    const cut = random.pick(texts);
    const inside = [...cut.matchAll(/(?<=\p{L})(?=\p{Ll})/gu)].map((match) => match.index);
    if (inside.length > 0 && random.chance(0.3)) {
      const place = random.pick(inside);
      lines.set(cut, [`${cut.slice(0, place)}-`, cut.slice(place)]);
    }
    const head = parts[0]!;
    if (/\p{L}-$/u.test(head) && random.chance(0.5)) {
      const glued = `${head.slice(0, -1)}more`;
      texts[texts.indexOf(head)] = glued;
      lines.set(glued, [head, 'more']);
    }
    const tail = random.pick(parts);
    if (texts.includes(tail) && /^\p{Ll}/u.test(tail) && random.chance(0.3)) {
      const glued = `p${tail}`;
      texts[texts.indexOf(tail)] = glued;
      lines.set(glued, ['p-', ...lines.get(tail)!]);
    }
    const pieces = texts.filter((text) => /\p{L}/u.test(text));
    const read = texts.flatMap((text) => lines.get(text)!).flatMap((line) => line.split(' '));
    made.push({ pieces, secrets: [value], read });
  }

  // And any words at all, with what was read of them.
  for (let run = 0; run < 300; run += 1) {
    const pieces = random.many(1, 5, () =>
      random.many(1, 4, () => random.pick(VOCABULARY)).join(' '),
    );
    const secrets = random.many(0, 2, () =>
      random.pick(['hunter2!x9', 'Winter2024!', 'correct-horse', '123', '42', 'a-b', API_KEY]),
    );
    const read = random.chance() ? pieces.flatMap((piece) => piece.split(' ')) : [];
    if (random.chance(0.3)) read.push(random.pick(VOCABULARY));
    made.push({ pieces, secrets, read });
  }

  return [...fixed, ...made].map(({ pieces, secrets, read }) => ({
    pieces,
    secrets,
    read,
    held: [...sensitivePieces(pieces, secrets, read)].sort((a, b) => a - b),
  }));
}

function readFromCases() {
  const lines = [
    row(0, [0, 'Sign'], [50, 'in'], [80, 'to'], [110, 'your']),
    row(20, [0, 'account'], [70, 'and'], [100, 'keep'], [140, 'going']),
    row(40, [0, 'Cancel'], [60, 'Help']),
  ];
  const broken = [
    row(0, [0, 'a'], [20, 'very'], [60, 'long'], [100, 'trans-']),
    row(20, [0, 'lation'], [60, 'of'], [80, 'a'], [100, 'line']),
  ];
  const fixed: Array<[OcrLineDto[], string[]]> = [
    [
      lines,
      [
        'Sign in to your',
        'in to',
        'Sign in to your account and keep going',
        'account and keep going Cancel',
        'Sign\nin  to your ',
        '',
        'Sig',
        'Sign into',
        'your to in Sign',
        'Cancel Help Sign',
        'in to account and',
        'Sign in to your password',
      ],
    ],
    [
      broken,
      [
        'a very long translation of a line',
        'a very long trans- lation',
        'translation',
        'a very long translatio',
      ],
    ],
  ];
  const random = randomOf(13);
  const words = [
    'the',
    'File',
    'save',
    'é',
    'Ünit',
    '3-',
    'trans-',
    'la-',
    'tion',
    '-',
    'x.',
    '12',
  ];
  for (let run = 0; run < 80; run += 1) {
    const reading = random.many(1, 8, (index) => {
      let x = random.chance(0.8) ? 0 : random.int(0, 300);
      const boxes = random.many(1, 7, () => {
        const text = random.pick(words);
        const bbox = { x, y: index * 20, width: text.length * 8, height: 16 };
        x += bbox.width + (random.chance(0.85) ? 6 : 40);
        return { text, confidence: 1, bbox };
      });
      return lineOf(boxes);
    });
    const segments = segmentsOf(reading).map((segment) => segment.text);
    fixed.push([
      reading,
      [
        ...segments,
        ...segments.map((text) => `${text} unread`),
        ...segments.map((text) => text.slice(1)),
      ],
    ]);
  }
  return fixed.map(([reading, pieces]) => {
    const read = wordsByLine(reading);
    return { lines: read, pieces: pieces.map((piece) => [piece, isReadFrom(piece, read)]) };
  });
}

function replyCases() {
  const object = '{"0":"Uno","1":"Dos"}';
  const replies: Array<[string, number]> = [
    ['{"1":"Dos","0":"Uno"}', 2],
    ['{"0":"Uno","1":7,"2":"  ","4":"x"}', 4],
    ['["Uno","Dos"]', 2],
    ['"Uno"', 2],
    ['null', 2],
    ['Here is the translation: Uno', 2],
    ['Sure! {"0":"Uno"} Anything else?', 2],
    ['{"a":"Uno"}', 2],
    ['{"0":"Uno","1":"Do', 2],
    ['```json\n{"0":"Uno"}\n```', 1],
    ['Here you go:\n```\n{"0":"Uno"}\n```\nDone.', 1],
    [JSON.stringify({ 0: 'Cierre la etiqueta </think>', 1: '```python', 2: '```bash' }), 3],
    ['{"0":"a\\n\\tb  c","1":"\\u202e\\u0007x y","2":"   "}', 3],
    [`{"0":"${'é'.repeat(3100)}"}`, 1],
    [`{"0":"${'😀'.repeat(1600)}"}`, 1],
    [`{"0":"${'x'.repeat(2999)}😀"}`, 1],
    ['{"0":"Uno","0":"Dos"}', 1],
  ];
  const wraps = [
    (json: string) => json,
    (json: string) => `\n  ${json}\n`,
    (json: string) => `\u00a0${json}\ufeff`,
    (json: string) => `<think>plan {"0":"no"}</think>${json}`,
    (json: string) => `<thinking>a</thinking>  <think>b</think>\n${json}`,
    (json: string) => `<THINK>c</THINK>${json}`,
    (json: string) => `<think>never closed ${json}`,
    (json: string) => `reasoning without its start</think>${json}`,
    (json: string) => `x</think>y</think>\n${json}`,
    (json: string) => `${json}<think>after</think>`,
    (json: string) => `${json}\n<think>after {"0":"no"}</think>  `,
    (json: string) => `a</think>${json}<think>and <think>again</think>`,
    (json: string) => `\`\`\`json\n${json}\n\`\`\``,
    (json: string) => `\`\`\`json\r\n${json}\r\n\`\`\`\r\n`,
    (json: string) => `Here:\n\`\`\`\n${json}\n\`\`\`\n\`\`\`\nmore\n\`\`\``,
    (json: string) => `\`\`\`${json}\`\`\``,
    (json: string) => `\`\`\`json ${json} \`\`\``,
    (json: string) => `Sure \`\`\`json ${json}\`\`\` done`,
    (json: string) => `\`\`\`json\n${json}\n\`\`\`\n<think>x</think>`,
    (json: string) => `<think>\`\`\`json\n{"0":"no"}\n\`\`\`</think>\`\`\`json\n${json}\n\`\`\``,
    (json: string) => `  \`\`\`\n${json}\n  \`\`\`  `,
    (json: string) => `\`\`\`json\n${json}`,
    (json: string) => `${json}\n\`\`\``,
  ];
  for (const wrap of wraps) replies.push([wrap(object), 2]);
  return replies.map(([reply, count]) => ({
    reply,
    count,
    expected: parseTranslations(reply, count),
  }));
}

export function translationCases() {
  const cases = {
    messages: TRANSLATE_CODES.map((code) => ({
      code,
      pieces: [
        'Save',
        'Open "file"',
        'नमस्ते\u2028\u0007\t',
        ...Array.from({ length: 9 }, (_, i) => `${i}`),
      ],
    })).map(({ code, pieces }) => ({ code, pieces, messages: translationMessages(pieces, code) })),
    limits: [
      Array.from({ length: 60 }, () => 'a'),
      Array.from({ length: 61 }, () => 'a'),
      ['a'.repeat(1000)],
      ['a'.repeat(1001)],
      ['😀'.repeat(500)],
      ['😀'.repeat(501)],
      Array.from({ length: 4 }, () => 'a'.repeat(1000)),
      [...Array.from({ length: 4 }, () => 'a'.repeat(1000)), 'a'],
    ].map((pieces) => ({ pieces, within: withinTranslateLimits(pieces) })),
    readings: readingCases(),
    piecesSecrets: piecesCases(),
    held: heldCases(),
    readFrom: readFromCases(),
    replies: replyCases(),
  };
  // A value of the shape of a token stands as a name, so that no file here holds one; the Rust test puts it back.
  const named = [
    [API_KEY, '{KEY}'],
    [BEGIN, '{BEGIN}'],
    [END, '{END}'],
  ] as const;
  const text = named.reduce(
    (now, [value, name]) => now.replaceAll(value, name),
    JSON.stringify(cases),
  );
  return JSON.parse(text) as typeof cases;
}
