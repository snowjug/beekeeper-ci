# Windows test of hive-all 2db8920: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51165748726

- install: success
- typecheck: success
- unit: success
- windows: failure
- installer: success
- e2e: failure

Unit tests: 0 of 34774 failed, 2 failing files or specs

## tests/e2e/assistant.spec.ts (e2e, 1 failing)
- [TO-18] pastes what was copied into a program that is named, after the yes in the bar: Error: expect(locator).toBeVisible() failed | Locator: getByText('Sent to bkverifyto').or(getByText('I could not bring bkverifyto to the front')) | Expected: visible | Error: strict mode violation: getByText('Sent to bkverifyto').or(getByText('I could not bring bkverifyto to the front')) resolved to 2 elements: | 1) <p class="text-[15px] font-semibold">Sent to bkverifyto</p> aka getByText('Sent to bkverifyto', { exact: true }) | 2) <div role="status" class="sr-only" aria-live="polite" aria-atomic="true">Sent to bkverifyto. I pressed Ctrl+V in bkverifyt…</div> aka getByText('Sent to bkverifyto. I pressed')

## tests/e2e/assistant.spec.ts (e2e, 1 failing)
- [TO-10] [TO-16] puts the window of a named program on the left half and back, and keeps it away while focus is on: Error: expect(locator).toBeVisible() failed | Locator: getByText('Focus ended') | Expected: visible | Error: strict mode violation: getByText('Focus ended') resolved to 2 elements: | 1) <p class="text-[15px] font-semibold">Focus ended</p> aka getByRole('paragraph') | 2) <div role="status" class="sr-only" aria-live="polite" aria-atomic="true">Focus ended</div> aka getByRole('status')

## verify:windows failures

**AG-07: The Developer Bee reads a project folder** (check: [AG-07] reads words beyond ASCII as echo é 日本 writes them)

```
AssertionError: expected '\ufffd ?? \r\n' to contain 'é 日本'
    at D:/a/beekeeper-ci/beekeeper-ci/tests/windows/commandRunner.windows.test.ts:88:42
    at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
    at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20
```

**TO-18: Cross-application content transfer** (check: [TO-18] pastes into the app that is named what another app copied)

```
Error: Still waiting for the pasted text.
    at until (D:/a/beekeeper-ci/beekeeper-ci/tests/windows/tools2/transfer.windows.test.ts:49:9)
    at D:/a/beekeeper-ci/beekeeper-ci/tests/windows/tools2/transfer.windows.test.ts:153:7
    at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20
```

**TO-18: Cross-application content transfer** (check: [TO-18] copies what is selected in one app with Ctrl+C and pastes it into another)

```
Error: Still waiting for the pasted selection.
    at until (D:/a/beekeeper-ci/beekeeper-ci/tests/windows/tools2/transfer.windows.test.ts:49:9)
    at D:/a/beekeeper-ci/beekeeper-ci/tests/windows/tools2/transfer.windows.test.ts:183:7
    at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20
```
