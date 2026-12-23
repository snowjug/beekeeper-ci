# Windows test of hive-all 0bd9d61: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51231472930

- install: success
- typecheck: success
- unit: failure
- windows: success
- installer: success
- e2e: success

Unit tests: 1 of 35201 failed, 1 failing files or specs

End to end: 99 passed, 0 failed, 0 flaky, 0 skipped

## tests/unit/main/capture/coverPicture.test.ts (unit, 1 failing)
- app.ts takes the screenshots, Capture Studio pictures and Circle pictures through the black-out of the programs that are never touched: AssertionError: expected 'import { randomBytes, randomUUID } fr…' to contain 'logger, capture: takePicture,' | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/capture/coverPicture.test.ts:78:17 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:1632:35 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:26 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:3338:20 | at new Promise (<anonymous>)

## verify:windows failures

No check failed.
