# Windows test of hive-all 23d8a0a: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/51429826724

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
- Linux: present=yes pages=success contract=failure clippy=success test=failure build=success photo=skipped vosk=success
    test names_find_apps_as_the_app_finds_them ... FAILED
    
    failures:
    
    ---- names_find_apps_as_the_app_finds_them stdout ----
    
    thread 'names_find_apps_as_the_app_finds_them' (5691) panicked at crates/beekeeper-core/tests/apps.rs:80:5:
    2 wrong:
    "chrom": rust [("google chrome", 0.9), ("chrome remote desktop", 0.7997142857142857)] launch "google chrome" / app [("google chrome", 0.98), ("chrome remote desktop", 0.8708)] "launch" "google chrome"
    "crow": rust [] none null / app [("google chrome", 0.98), ("chrome remote desktop", 0.8708)] "launch" "google chrome"
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        names_find_apps_as_the_app_finds_them
    
    test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
    
    error: test failed, to rerun pass `-p beekeeper-core --test apps`
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success
    test hears_the_wake_phrase_and_nothing_in_silence ... FAILED
    
    failures:
    
    ---- word_times_count_from_the_first_audio_of_the_recogniser stdout ----
    
    thread 'word_times_count_from_the_first_audio_of_the_recogniser' (2372) panicked at crates\beekeeper-speech\tests\vosk.rs:90:10:
    libvosk: Library("LoadLibraryExW failed: The specified module could not be found. (os error 126) (D:/a/_temp/vosk/vosk-win64-0.3.45/libvosk.dll)")
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    ---- hears_the_wake_phrase_and_nothing_in_silence stdout ----
    
    thread 'hears_the_wake_phrase_and_nothing_in_silence' (3540) panicked at crates\beekeeper-speech\tests\vosk.rs:38:37:
    libvosk: Library("LoadLibraryExW failed: The specified module could not be found. (os error 126) (D:/a/_temp/vosk/vosk-win64-0.3.45/libvosk.dll)")
    
    
    failures:
        hears_the_wake_phrase_and_nothing_in_silence
        word_times_count_from_the_first_audio_of_the_recogniser
    
    test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
    
    error: test failed, to rerun pass `-p beekeeper-speech --test vosk`

Unit tests: 0 of 36231 failed, 0 failing files or specs

End to end: 140 passed, 0 failed, 0 flaky, 2 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)

## verify:windows failures

No check failed.
