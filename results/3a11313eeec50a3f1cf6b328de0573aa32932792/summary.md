# Windows test of hive-all 405dba6: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51441345348

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success
    test hears_the_wake_phrase_and_nothing_in_silence ... FAILED
    
    failures:
    
    ---- word_times_count_from_the_first_audio_of_the_recogniser stdout ----
    
    thread 'word_times_count_from_the_first_audio_of_the_recogniser' (2296) panicked at crates\beekeeper-speech\tests\vosk.rs:90:10:
    libvosk: Library("LoadLibraryExW failed: The specified module could not be found. (os error 126) (D:\\a\\_temp\\vosk\\vosk-win64-0.3.45\\libvosk.dll, not found)")
    
    ---- hears_the_wake_phrase_and_nothing_in_silence stdout ----
    
    thread 'hears_the_wake_phrase_and_nothing_in_silence' (7636) panicked at crates\beekeeper-speech\tests\vosk.rs:38:37:
    libvosk: Library("LoadLibraryExW failed: The specified module could not be found. (os error 126) (D:\\a\\_temp\\vosk\\vosk-win64-0.3.45\\libvosk.dll, not found)")
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        hears_the_wake_phrase_and_nothing_in_silence
        word_times_count_from_the_first_audio_of_the_recogniser
    
    test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
    
    error: test failed, to rerun pass `-p beekeeper-speech --test vosk`

Unit tests: 0 of 36274 failed, 2 failing files or specs

End to end: 147 passed, 2 failed, 0 flaky, 3 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## tests/e2e/basics.spec.ts (e2e, 1 failing)
- "set volume to thirty" sets it: Error: expect(locator).toBeVisible() failed | Locator: locator('[data-card-kind="status"]').filter({ hasText: /audio/i }) | Expected: visible | Timeout: 90000ms | Error: element(s) not found | Call log:

## tests/e2e/basics.spec.ts (e2e, 1 failing)
- "play jazz music on youtube" opens the browser: Error: The effect did not come. The bar showed: “play jazz music on you tube” Search “play jazz music on you tube”

## verify:windows failures

No check failed.
