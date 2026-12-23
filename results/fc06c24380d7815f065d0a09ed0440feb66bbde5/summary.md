# Windows test of hive-all d9a3dfb: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51328583988

- install: success
- typecheck: success
- unit: failure
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
- Linux: present=yes pages=success contract=failure clippy=success test=success build=success photo=skipped vosk=success
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success
- Windows: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=failure

Unit tests: 1 of 35710 failed, 1 failing files or specs

## tests/unit/renderer/settings/app.test.tsx (unit, 1 failing)
- Settings window reaches the Memory page, and its switches, with the keyboard alone: Error: expect(element).toHaveFocus() | Expected element with focus: | <button | aria-checked="false" | aria-label="Remember what I ask Beekeeper to remember" | class="relative inline-flex h-6 shrink-0 cursor-pointer items-center rounded-full border border-line transition-colors duration-[var(--bk-dur-base)] disabled:cursor-not-allowed disabled:opacity-50 bg-sunken"

## verify:windows failures

No check failed.
