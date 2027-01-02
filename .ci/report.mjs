// Summarises one Windows test run and pushes it to the branch ci-results, where the build VM's tester reads it.
import { execFileSync } from 'node:child_process';
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join, relative } from 'node:path';

const source = readFileSync('.ci/source', 'utf8').trim();
const mode = readFileSync('.ci/mode', 'utf8').trim();
const outcomes = Object.fromEntries(
  (process.env.OUTCOMES ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((p) => p.split('=')),
);
const json = (file) => {
  try {
    return JSON.parse(readFileSync(file, 'utf8'));
  } catch {
    return null;
  }
};
// Terminal colour codes, which start with ESC (a control character that lint does not allow in a regex literal).
const ANSI = new RegExp(`${String.fromCharCode(27)}\\[[0-9;]*m`, 'g');
// The start and the end of a long message: a failed "toContain" carries what it did find at the end of what it received.
const cut = (text, most) =>
  text.length <= most ? text : `${text.slice(0, most / 4)} […] ${text.slice(-(most * 3) / 4)}`;
const brief = (text, most = 700) =>
  cut(
    String(text ?? '')
      .replace(ANSI, '')
      .split('\n')
      .map((line) => line.trim())
      .filter(Boolean)
      .slice(0, 6)
      .join(' | '),
    most,
  );

const failures = [];
const unit = json('ci-out/unit.json');
for (const file of unit?.testResults ?? []) {
  const bad = (file.assertionResults ?? []).filter((t) => t.status === 'failed');
  if (file.status !== 'failed' && !bad.length) continue;
  failures.push({
    step: 'unit',
    file: relative(process.cwd(), file.name).replaceAll('\\', '/'),
    count: bad.length,
    tests: bad.length
      ? bad.slice(0, 8).map((t) => `${t.fullName}: ${brief(t.failureMessages?.[0], 1500)}`)
      : [brief(file.message, 1500)],
  });
}
const skipped = [];
const flaky = [];
const walk = (suite) => {
  for (const spec of suite.specs ?? []) {
    if (spec.tests?.some((t) => t.status === 'flaky'))
      flaky.push(`${spec.file ?? suite.file}: ${spec.title}`);
    if (spec.tests?.length && spec.tests.every((t) => t.status === 'skipped')) {
      const why = spec.tests[0].annotations?.find((a) => a.type === 'skip')?.description;
      skipped.push(`${spec.file ?? suite.file}: ${spec.title}${why ? ` (${brief(why)})` : ''}`);
    }
    if (spec.ok) continue;
    const error = spec.tests?.[0]?.results?.at(-1)?.error?.message;
    failures.push({
      step: 'e2e',
      file: `tests/e2e/${spec.file ?? suite.file}`,
      count: 1,
      tests: [`${spec.title}: ${brief(error, 4000)}`],
    });
  }
  for (const child of suite.suites ?? []) walk(child);
};
const e2e = json('ci-out/e2e.json');
for (const suite of e2e?.suites ?? []) walk(suite);

// What the jobs of the Rust app said (native/), one file a system.
const native = existsSync('ci-out/native')
  ? readdirSync('ci-out/native')
      .filter((name) => name.endsWith('.txt'))
      .map((name) => readFileSync(join('ci-out/native', name), 'utf8').trim().slice(0, 20000))
  : [];
const windowsReport = existsSync('windows-verification-report.md')
  ? readFileSync('windows-verification-report.md', 'utf8')
  : '';
const from = windowsReport.indexOf('## Failures');
const to = from < 0 ? -1 : windowsReport.indexOf('\n## ', from + 2);
const windowsFails =
  from < 0 ? '' : windowsReport.slice(from, to < 0 ? undefined : to).slice(0, 20000);
const ok = mode === 'smoke' || Object.values(outcomes).every((o) => o === 'success');
const run = `${process.env.GITHUB_SERVER_URL}/${process.env.GITHUB_REPOSITORY}/actions/runs/${process.env.GITHUB_RUN_ID}`;
// What the type check and lint said when they failed: nowhere else can their errors be seen without signing in.
const said = ['typecheck', 'lint']
  .filter((step) => outcomes[step] === 'failure' && existsSync(`ci-out/${step}.txt`))
  .map((step) => {
    const words = readFileSync(`ci-out/${step}.txt`, 'utf8').replace(ANSI, '').trim().slice(-5000);
    return `## ${step}\n\`\`\`\n${words}\n\`\`\``;
  });
const summary = {
  source,
  mode,
  ok,
  outcomes,
  run,
  failures: failures.slice(0, 80),
  e2e: e2e?.stats ?? null,
  skipped,
  native,
};

const md = [
  `# Windows test of hive-all ${source.slice(0, 7)}: ${ok ? 'PASS' : 'FAIL'}`,
  run,
  Object.entries(outcomes)
    .map(([step, outcome]) => `- ${step}: ${outcome}`)
    .join('\n'),
  ...said,
  native.length ? `## native (Rust app)\n${native.join('\n')}` : '',
  unit
    ? `Unit tests: ${unit.numFailedTests} of ${unit.numTotalTests} failed, ${failures.length} failing files or specs`
    : '',
  e2e?.stats
    ? `End to end: ${e2e.stats.expected} passed, ${e2e.stats.unexpected} failed, ${e2e.stats.flaky} flaky, ${e2e.stats.skipped} skipped`
    : '',
  skipped.length
    ? `## e2e skipped\n${skipped
        .slice(0, 60)
        .map((s) => `- ${s}`)
        .join('\n')}`
    : '',
  flaky.length
    ? `## e2e passed only on a retry (make these steady)\n${flaky
        .slice(0, 40)
        .map((s) => `- ${s}`)
        .join('\n')}`
    : '',
  ...failures
    .slice(0, 80)
    .map(
      (f) =>
        `## ${f.file} (${f.step}, ${f.count} failing)\n${f.tests.map((t) => `- ${t}`).join('\n')}`,
    ),
  windowsFails ? windowsFails.replace('## Failures', '## verify:windows failures') : '',
]
  .filter(Boolean)
  .join('\n\n');

const dir = mkdtempSync(join(tmpdir(), 'ci-results-'));
const git = (...args) => execFileSync('git', args, { cwd: dir, stdio: 'pipe' });
git('init', '-q');
git(
  'remote',
  'add',
  'origin',
  `https://x-access-token:${process.env.GH_TOKEN}@github.com/${process.env.GITHUB_REPOSITORY}.git`,
);
try {
  git('fetch', '-q', '--depth', '1', 'origin', 'ci-results');
  git('checkout', '-q', '-B', 'ci-results', 'FETCH_HEAD');
} catch {
  git('checkout', '-q', '--orphan', 'ci-results');
}
const out = join(dir, 'results', process.env.GITHUB_SHA);
mkdirSync(out, { recursive: true });
writeFileSync(join(out, 'summary.json'), JSON.stringify(summary, null, 2));
writeFileSync(join(out, 'summary.md'), md);
if (windowsReport) writeFileSync(join(out, 'windows-verification-report.md'), windowsReport);
// Pictures that the Rust app's jobs and e2e specs took of the Windows screen (ci-out/shots/*.png): the builders look at
// them. The Rust app's first, so that the cap never drops them.
const shots = ['ci-out/native/shots', 'ci-out/shots']
  .filter((dir) => existsSync(dir))
  .flatMap((dir) => readdirSync(dir).map((name) => join(dir, name)))
  .filter((path) => /\.(png|jpg)$/i.test(path) && statSync(path).size < 2_000_000)
  .slice(0, 120);
if (shots.length) mkdirSync(join(out, 'shots'), { recursive: true });
for (const path of shots) copyFileSync(path, join(out, 'shots', basename(path)));
git('add', '-A');
git(
  '-c',
  'user.name=windows-test',
  '-c',
  'user.email=windows-test@users.noreply.github.com',
  'commit',
  '-q',
  '-m',
  `result of ${source.slice(0, 7)}: ${ok ? 'pass' : 'fail'}`,
);
git('push', '-q', 'origin', 'ci-results');
console.log(md.slice(0, 6000));
