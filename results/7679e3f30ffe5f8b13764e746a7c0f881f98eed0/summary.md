# Windows test of hive-all 5ba35c7: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51517789678

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
| ms | first | after idle | warm | budget |
|---|---|---|---|---|
| bar shown | 31 | 31 | - | 100 |
| listening | - | - | - | 300 |
| early start, from the last word | - | - | - | - |
| silence waited | - | - | - | - |
| recognition | - | - | - | - |
| action | - | - | - | - |
| last word to action | - | - | - | 150 |
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped latency=skipped
- Windows: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=success latency=success
    | ms | first | after idle | warm | budget |
    |---|---|---|---|---|
    | bar shown | 31 | 31 | - | 100 |
    | listening | - | - | - | 300 |
    | early start, from the last word | - | - | - | - |
    | silence waited | - | - | - | - |
    | recognition | - | - | - | - |
    | action | - | - | - | - |
    | last word to action | - | - | - | 150 |
    latency: start hotkey
    latency: shown 31
    latency: start hotkey
    latency: shown 31
    app: Not in the Rust app yet: voice:listen

Unit tests: 0 of 36563 failed, 5 failing files or specs

End to end: 143 passed, 5 failed, 0 flaky, 9 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)
- dictation.spec.ts: types the transcript into the app that has the focus and hides the pill (Windows did not give the test window the keyboard focus (locked session?))
- dictation.spec.ts: Esc cancels a running dictation and nothing is recognised or typed (real key press) (Windows did not give the test window the keyboard focus (locked session?))
- dictation.spec.ts: paste mode types through the clipboard and then gives the old clipboard back (Windows did not give the test window the keyboard focus (locked session?))
- dictation.spec.ts: does not type into another app when the focus moved: the text goes to the clipboard (Windows did not give the test window the keyboard focus (locked session?))
- dictation.spec.ts: Alt+Shift+D starts a dictation and the second press finishes it (real key presses) (Windows did not give the test window the keyboard focus (locked session?))

## tests/e2e/basics.spec.ts (e2e, 1 failing)
- "open youtube in brave browser" opens YouTube in Brave: Error: The effect did not come. The bar showed:

## tests/e2e/basics.spec.ts (e2e, 1 failing)
- "search the web for cats" opens the browser: Error: The effect did not come. The bar showed:

## tests/e2e/basics.spec.ts (e2e, 1 failing)
- "play jazz music on youtube" opens the browser: Error: The effect did not come. The bar showed:

## tests/e2e/scroll-capture.spec.ts (e2e, 1 failing)
- takes the whole of a web page with a sticky header and a fixed footer: Error: expect(received).toBe(expected) // Object.is equality | Expected: 2 | Received: 1 | Call Log: | - Timeout 150000ms exceeded while waiting on the predicate

## tests/e2e/scroll-capture.spec.ts (e2e, 1 failing)
- takes the whole of a text file in Notepad: Error: expect(received).toBe(expected) // Object.is equality | Expected: 2 | Received: 1 | Call Log: | - Timeout 150000ms exceeded while waiting on the predicate

## verify:windows failures

No check failed.
