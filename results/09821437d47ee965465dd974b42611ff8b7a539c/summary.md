# Windows test of hive-all 7ffd731: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51367342152

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
- Linux: present=yes pages=success contract=failure clippy=success test=success build=success photo=skipped vosk=success
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success
    test word_times_count_from_the_first_audio_of_the_recogniser ... FAILED
    
    failures:
    
    ---- hears_the_wake_phrase_and_nothing_in_silence stdout ----
    
    thread 'hears_the_wake_phrase_and_nothing_in_silence' (2824) panicked at crates\beekeeper-speech\tests\vosk.rs:38:37:
    libvosk: Library("LoadLibraryExW failed")
    
    ---- word_times_count_from_the_first_audio_of_the_recogniser stdout ----
    
    thread 'word_times_count_from_the_first_audio_of_the_recogniser' (5588) panicked at crates\beekeeper-speech\tests\vosk.rs:90:10:
    libvosk: Library("LoadLibraryExW failed")
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        hears_the_wake_phrase_and_nothing_in_silence
        word_times_count_from_the_first_audio_of_the_recogniser
    
    test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
    
    error: test failed, to rerun pass `-p beekeeper-speech --test vosk`

Unit tests: 0 of 35975 failed, 1 failing files or specs

End to end: 137 passed, 1 failed, 1 flaky, 2 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)

## e2e passed only on a retry (make these steady)
- scroll-capture.spec.ts: takes the whole of a web page with a sticky header and a fixed footer

## tests/e2e/scroll-capture.spec.ts (e2e, 1 failing)
- takes the whole of a text file in Notepad: Error: Command failed: powershell.exe -NoProfile -Command Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -like '*' } | ForEach-Object { $_.Id }

## verify:windows failures

No check failed.
