# Windows test of hive-all 90cbd96: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51354467602

- install: success
- typecheck: success
- unit: failure
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
- Linux: present=yes pages=success contract=failure clippy=success test=success build=success photo=skipped vosk=success
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success

Unit tests: 2 of 35913 failed, 4 failing files or specs

End to end: 132 passed, 2 failed, 1 flaky, 2 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)

## e2e passed only on a retry (make these steady)
- scroll-capture.spec.ts: takes the whole of a web page with a sticky header and a fixed footer

## tests/unit/main/capture/coverPicture.test.ts (unit, 1 failing)
- app.ts takes the screenshots, Capture Studio pictures and Circle pictures through the black-out of the programs that are never touched: AssertionError: expected 'import { randomBytes, randomUUID } fr…' to contain 'const capture = await takePicture(dis…' | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/capture/coverPicture.test.ts:77:17 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:1632:35 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:26 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:3338:20 | at new Promise (<anonymous>)

## tests/unit/shared/docs/privacyTables.test.ts (unit, 1 failing)
- the tables of PRIVACY.md have the same first cell only once each: AssertionError: under "What stays on your PC": expected [ 'Capture Studio screenshots' ] to deeply equal [] | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/shared/docs/privacyTables.test.ts:43:49 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:1632:35 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:26 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:3338:20 | at new Promise (<anonymous>)

## tests/e2e/scroll-capture.spec.ts (e2e, 1 failing)
- takes the whole of a text file in Notepad: Error: Command failed: powershell.exe -NoProfile -Command Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -like '*' } | ForEach-Object { $_.Id }

## tests/e2e/workflows.spec.ts (e2e, 1 failing)
- a step that keeps not working is pointed out on the row of its workflow and when it is edited, and removed there (LE-16, LE-11): Error: expect(locator).toHaveCount(expected) failed | Locator:  getByRole('button', { name: 'Allow', exact: true }) | Expected: 1 | Received: 0 | Timeout:  15000ms | Call log:

## verify:windows failures

No check failed.
