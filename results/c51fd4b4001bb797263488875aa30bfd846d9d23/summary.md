# Windows test of hive-all 7f5e105: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51536137854

- install: success
- typecheck: success
- unit: failure
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped latency=skipped
- Windows: present=yes pages=success contract=skipped clippy=success test=cancelled build=skipped photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped

Unit tests: 1 of 36593 failed, 2 failing files or specs

End to end: 152 passed, 1 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## tests/unit/renderer/settings/networkList.test.tsx (unit, 1 failing)
- the list of what can use the internet, in Settings > Privacy has an entry for every row of the table of PRIVACY.md, and a row that has none fails here: AssertionError: PRIVACY.md lists "Live listening (Rust app)" and the page has no name for it: expected undefined to be defined | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/renderer/settings/networkList.test.tsx:71:82 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:1632:35 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:26 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:3338:20 | at new Promise (<anonymous>)

## tests/e2e/basics.spec.ts (e2e, 1 failing)
- "open youtube in brave browser" spoken opens YouTube in Brave: Error: The effect did not come. The bar showed: I couldn't find "youtube and bray browser" It doesn't look like an app that is installed on this PC. Search the web I couldn't find "youtube and bray browser". It doesn't look like an app that is installed on this PC. Heard: "open you tube and bray browser" -> open-app: I couldn't find "youtube and bray browser". It doesn't look like an app that is installed on this PC.. Running:

## verify:windows failures

No check failed.
