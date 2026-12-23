# Windows test of hive-all 527a562: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51342221036

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
- Linux: present=yes pages=success contract=failure clippy=success test=success build=success photo=skipped vosk=success
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success
- Windows: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=failure

Unit tests: 0 of 35872 failed, 3 failing files or specs

End to end: 128 passed, 3 failed, 0 flaky, 2 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)

## tests/e2e/trigger-shots.spec.ts (e2e, 1 failing)
- the listening glow is one soft light round the screen at 150%: Error: expect(received).toBeGreaterThan(expected) | Expected: > 40 | Received:   0

## tests/e2e/trigger-shots.spec.ts (e2e, 1 failing)
- the listening glow is one soft light round the screen at 200%: Error: expect(received).toBeGreaterThan(expected) | Expected: > 40 | Received:   0

## tests/e2e/workflows.spec.ts (e2e, 1 failing)
- a step that keeps not working is pointed out on the row of its workflow and when it is edited, and removed there (LE-16, LE-11): Error: expect(locator).toHaveCount(expected) failed | Locator:  getByRole('button', { name: 'Allow', exact: true }) | Expected: 1 | Received: 0 | Timeout:  15000ms | Call log:

## verify:windows failures

No check failed.
