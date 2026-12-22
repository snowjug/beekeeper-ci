# Windows test of hive-all 5dfe3b3: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51140093260

- install: success
- typecheck: success
- unit: failure
- windows: success
- installer: success
- e2e: success

Unit tests: 1 of 34401 failed, 1 failing files or specs

## tests/unit/main/memory/appWiring.test.ts (unit, 1 failing)
- app.ts puts the memory in tells the assistant whether a confirmation waits, counts down or runs, a window of the workflows is open or a change is being put back, so that a stop is not given to the memory while one does: a restart that counts down is ended by it, and so are the window (c-sec 142849 F1) and the putting back (c-cor 063119 F1): AssertionError: expected '() => confirmations.activeCount() > 0…' to be '() => confirmations.activeCount() > 0…' // Object.is equality | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/memory/appWiring.test.ts:98:54 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:1632:35 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:26 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:3338:20 | at new Promise (<anonymous>)

## verify:windows failures

No check failed.
