// The speed budgets on a real machine (CI): makes the recording that the fake microphone plays, and reads the app's stage
// lines (BEEKEEPER_LATENCY=1) back into a table.
//
//   node native/gen/latency.mjs wav <said.wav> <mic.wav>   pads a 16 kHz mono 16-bit recording; prints where speech ends
//   node native/gen/latency.mjs report <log> <speechEndMs>  prints the table, and fails when something is over the limits
//                                                            below (BEEKEEPER_LATENCY_LIMITS=0: only says so)
import { readFileSync, writeFileSync } from 'node:fs';

/** The owner's budgets, in milliseconds. */
const TARGETS = { shown: 100, listening: 300, speechToAction: 150, onScreen: 150, ready: 1000 };
/** What CI fails over: tighten as the app gets faster, never loosen. The warm request's are unset until measured. */
const LIMITS = { ready: TARGETS.ready };
/** The screenshot, Circle to Search and its text reading: names, the stage at which each is done, and its budget. */
const CAPTURES = {
  capture: ['screenshot', 'studio-shown', TARGETS.onScreen],
  circle: ['Circle to Search', 'circle-shown', TARGETS.onScreen],
  ocr: ['Circle text read', 'text-read'],
};

const LEAD_MS = 200;
const TAIL_MS = 6000;
const RATE = 16000;

/** The samples of a PCM WAV file, 16 kHz mono 16-bit. */
function samplesOf(wav) {
  if (wav.toString('ascii', 0, 4) !== 'RIFF' || wav.toString('ascii', 8, 12) !== 'WAVE')
    throw new Error('not a WAV file');
  let samples = null;
  for (let at = 12; at + 8 <= wav.length;) {
    const id = wav.toString('ascii', at, at + 4);
    const size = wav.readUInt32LE(at + 4);
    const body = wav.subarray(at + 8, at + 8 + size);
    if (id === 'fmt ') {
      const [format, channels, rate, bits] = [0, 2, 4, 14].map((o) =>
        o === 4 ? body.readUInt32LE(o) : body.readUInt16LE(o),
      );
      if (format !== 1 || channels !== 1 || rate !== RATE || bits !== 16)
        throw new Error(`not 16 kHz mono 16-bit PCM: ${format} ${channels} ${rate} ${bits}`);
    }
    if (id === 'data') samples = body;
    at += 8 + size + (size % 2);
  }
  if (samples === null) throw new Error('no data chunk');
  return new Int16Array(
    samples.buffer.slice(samples.byteOffset, samples.byteOffset + samples.length),
  );
}

function wavOf(samples) {
  const data = Buffer.from(samples.buffer, samples.byteOffset, samples.byteLength);
  const header = Buffer.alloc(44);
  header.write('RIFF', 0);
  header.writeUInt32LE(36 + data.length, 4);
  header.write('WAVEfmt ', 8);
  header.writeUInt32LE(16, 16);
  header.writeUInt16LE(1, 20);
  header.writeUInt16LE(1, 22);
  header.writeUInt32LE(RATE, 24);
  header.writeUInt32LE(RATE * 2, 28);
  header.writeUInt16LE(2, 32);
  header.writeUInt16LE(16, 34);
  header.write('data', 36);
  header.writeUInt32LE(data.length, 40);
  return Buffer.concat([header, data]);
}

/** The recording between silences, and the millisecond at which its speech ends. */
export function padded(said) {
  const voice = samplesOf(said);
  let last = voice.length - 1;
  while (last > 0 && Math.abs(voice[last]) < 500) last -= 1;
  const lead = (LEAD_MS * RATE) / 1000;
  const all = new Int16Array(lead + voice.length + (TAIL_MS * RATE) / 1000);
  all.set(voice, lead);
  return { wav: wavOf(all), speechEndMs: Math.round(((lead + last) * 1000) / RATE) };
}

/** One entry per request ("latency: start <source>"): the first time of each stage after it, 0 ms included. */
export function requests(log) {
  const all = [];
  const lines = /^latency: (?:start ([\w-]+)|([\w-]+) (\d+))\s*$/gm;
  for (const [, source, stage, ms] of log.matchAll(lines)) {
    if (source !== undefined) all.push({ source });
    else if (all.length > 0 && !(stage in all.at(-1))) all.at(-1)[stage] = Number(ms);
  }
  return all;
}

/** The budgets' measures of one request; null where a stage was not reached. Below zero: before the last word. */
export function measures(request, speechEndMs) {
  const spoken = request.listening === undefined ? undefined : request.listening + speechEndMs;
  const minus = (a, b) => (a === undefined || b === undefined ? null : a - b);
  return {
    shown: request.shown ?? null,
    listening: request.listening ?? null,
    endOfSpeech: minus(request.heard, spoken),
    recognition: minus(request.recognized, request.heard),
    action: minus(request.acted, request.asked),
    speechToAction: minus(request.acted, spoken),
  };
}

const ROWS = [
  ['shown', 'bar shown'],
  ['listening', 'listening'],
  ['endOfSpeech', 'silence waited'],
  ['recognition', 'recognition'],
  ['action', 'action'],
  ['speechToAction', 'last word to action'],
];

const cell = (value) => (value === null || value === undefined ? '-' : `${value}`);

const barRequests = (all) => all.filter((request) => !Object.hasOwn(CAPTURES, request.source));

const stageAt = (log, stage) => new RegExp(`^latency: ${stage} (\\d+)\\s*$`, 'm').exec(log)?.[1];

/** The cold start: from the launch to the end of the setup and to a bar that can be used, said once before any request. */
export function coldStart(log) {
  const at = (stage) => stageAt(log, stage) ?? '-';
  return `cold start ms: setup ${at('setup')}, ready ${at('ready')} (budget ${TARGETS.ready})`;
}

/** What is over its limit: the cold start (also when it never came), and the warm request's stages. */
export function overLimits(log, speechEndMs) {
  const third = barRequests(requests(log))[2];
  const ready = stageAt(log, 'ready');
  const measured = {
    ...(third === undefined ? {} : measures(third, speechEndMs)),
    ready: ready === undefined ? undefined : Number(ready),
  };
  return Object.entries(LIMITS)
    .filter(([key, limit]) => !(measured[key] <= limit))
    .map(([key, limit]) => `over the limit: ${key} ${cell(measured[key])} > ${limit}`);
}

/** The bar's requests of the CI step in order, spoken ones then typed ones; then each screenshot and Circle to Search. */
export function tables(all, speechEndMs) {
  const names = ['first', 'after idle', 'warm', 'typed', 'typed app'];
  const found = barRequests(all).map((request) => measures(request, speechEndMs));
  const columns = names.slice(0, Math.max(3, Math.min(names.length, found.length)));
  const lines = [
    `| ms | ${columns.join(' | ')} | budget |`,
    `|---|${columns.map(() => '---|').join('')}---|`,
    ...ROWS.map(
      ([key, label]) =>
        `| ${label} | ${columns.map((_, i) => cell(found[i]?.[key])).join(' | ')} | ${cell(TARGETS[key])} |`,
    ),
  ];
  const taken = all.filter((request) => Object.hasOwn(CAPTURES, request.source));
  if (taken.length === 0) return lines;
  return [
    ...lines,
    '',
    '| capture ms | screen read | on screen | budget |',
    '|---|---|---|---|',
    ...taken.map((request) => {
      const [name, done, budget] = CAPTURES[request.source];
      return `| ${name} | ${cell(request['screen-read'])} | ${cell(request[done])} | ${cell(budget)} |`;
    }),
  ];
}

/** The owner's budget from the last word of a spoken search to its page (2 January). */
const PAGE_BUDGET = 500;

/**
 * The spoken searches of the CI step: from the last word to the action, and to the page that the browser shows, which
 * the step times from the shortcut (`pages`, in order; NaN where none came).
 */
export function searches(all, speechEndMs, pages) {
  return barRequests(all).map((request, i) => {
    const { speechToAction, endOfSpeech, recognition, action } = measures(request, speechEndMs);
    const page =
      Number.isFinite(pages[i]) && request.listening !== undefined
        ? pages[i] - request.listening - speechEndMs
        : null;
    // What the time to the action was spent on, and how the listener ended the request.
    const ended = Object.keys(request).find((stage) => stage.startsWith('ended-'));
    const spent = `silence waited ${cell(endOfSpeech)}, recognition ${cell(recognition)}, action ${cell(action)}`;
    return `search ${i + 1}: last word to action ${cell(speechToAction)} ms (${spent}${ended ? `, ${ended}` : ''}), to Google's page ${cell(page)} ms (budget ${PAGE_BUDGET})`;
  });
}

function report(log, speechEndMs) {
  console.log([coldStart(log), '', ...tables(requests(log), speechEndMs)].join('\n'));
  const over = overLimits(log, speechEndMs);
  for (const line of over) console.log(line);
  return over.length === 0 || process.env.BEEKEEPER_LATENCY_LIMITS === '0' ? 0 : 1;
}

const [command, ...args] = process.argv.slice(2);
if (command === 'wav') {
  const { wav, speechEndMs } = padded(readFileSync(args[0]));
  writeFileSync(args[1], wav);
  console.log(speechEndMs);
} else if (command === 'report') {
  process.exitCode = report(readFileSync(args[0], 'utf8'), Number(args[1]));
} else if (command === 'search') {
  const [log, speechEndMs, ...pages] = args;
  const found = requests(readFileSync(log, 'utf8'));
  console.log(searches(found, Number(speechEndMs), pages.map(Number)).join('\n'));
}
