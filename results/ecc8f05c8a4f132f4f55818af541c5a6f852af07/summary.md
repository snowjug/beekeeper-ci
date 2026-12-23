# Windows test of hive-all 90f74d1: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51239207761

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: failure

Unit tests: 0 of 35252 failed, 1 failing files or specs

End to end: 98 passed, 1 failed, 0 flaky, 0 skipped

## tests/e2e/bees.spec.ts (e2e, 1 failing)
- [GU-07] a card number in a note does not reach the model that reads the notes: Error: expect(locator).toBeVisible() failed | Locator: getByText('You have one note.').first() | Expected: visible | Timeout: 60000ms | Error: element(s) not found | Call log:

## verify:windows failures

No check failed.
