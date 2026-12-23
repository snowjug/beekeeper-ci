# Windows test of hive-all c6efd31: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/51417851591

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
- Linux: present=yes pages=success contract=failure clippy=success test=failure build=success photo=skipped vosk=success
    test names_mean_the_programs_that_the_app_takes_them_for ... FAILED
    
    failures:
    
    ---- names_mean_the_programs_that_the_app_takes_them_for stdout ----
    
    thread 'names_mean_the_programs_that_the_app_takes_them_for' (5488) panicked at crates/beekeeper-core/tests/processes.rs:41:5:
    1 wrong:
    ["notepad",[104,105],null] / ["notepad",[104],null]
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        names_mean_the_programs_that_the_app_takes_them_for
    
    test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
    
    error: test failed, to rerun pass `-p beekeeper-core --test processes`
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success
    test hears_the_wake_phrase_and_nothing_in_silence ... FAILED
    
    failures:
    
    ---- word_times_count_from_the_first_audio_of_the_recogniser stdout ----
    
    thread 'word_times_count_from_the_first_audio_of_the_recogniser' (5672) panicked at crates\beekeeper-speech\tests\vosk.rs:90:10:
    libvosk: Library("LoadLibraryExW failed: The specified module could not be found. (os error 126) (D:/a/_temp/vosk/vosk-win64-0.3.45/libvosk.dll)")
    
    ---- hears_the_wake_phrase_and_nothing_in_silence stdout ----
    
    thread 'hears_the_wake_phrase_and_nothing_in_silence' (1624) panicked at crates\beekeeper-speech\tests\vosk.rs:38:37:
    libvosk: Library("LoadLibraryExW failed: The specified module could not be found. (os error 126) (D:/a/_temp/vosk/vosk-win64-0.3.45/libvosk.dll)")
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        hears_the_wake_phrase_and_nothing_in_silence
        word_times_count_from_the_first_audio_of_the_recogniser
    
    test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
    
    error: test failed, to rerun pass `-p beekeeper-speech --test vosk`

Unit tests: 0 of 36177 failed, 0 failing files or specs

End to end: 137 passed, 0 failed, 3 flaky, 2 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)

## e2e passed only on a retry (make these steady)
- aa-trigger-shots.spec.ts: the bar and the glow while it listens, light
- scroll-capture.spec.ts: takes the whole of a web page with a sticky header and a fixed footer
- scroll-capture.spec.ts: takes the whole of a text file in Notepad

## verify:windows failures

No check failed.
