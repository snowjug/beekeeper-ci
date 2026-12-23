# Windows test of hive-all 577ed62: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/51393154427

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
- Linux: present=yes pages=success contract=failure clippy=success test=failure build=success photo=skipped vosk=success
    test requests_are_read_as_the_app_reads_them ... FAILED
    
    failures:
    
    ---- requests_are_read_as_the_app_reads_them stdout ----
    
    thread 'requests_are_read_as_the_app_reads_them' (5475) panicked at crates/beekeeper-core/tests/commands.rs:91:5:
    21 of 9132 wrong:
    "Calculator": app ["open-app",{"query":"calculator"},true] / rust null
    "Calculator" (heard): app ["open-app",{"query":"calculator"},true] / rust null
    "Open Microsoft Edge and search Mumbai local train timings": app ["web-search",{"engine":"bing","query":"mumbai local train timings"},true] / rust null
    "Open Microsoft Edge and search Mumbai local train timings" (heard): app ["web-search",{"engine":"bing","query":"mumbai local train timings"},true] / rust null
    "calc": app ["open-app",{"query":"calculator"},true] / rust null
    "calc" (heard): app ["open-app",{"query":"calculator"},true] / rust null
    "calculator": app ["open-app",{"query":"calculator"},true] / rust null
    "calculator" (heard): app ["open-app",{"query":"calculator"},true] / rust null
    "cancel all alarms" (heard): app ["alarm",{"action":"cancel","ask":true,"target":{"kind":"all"}},true] / rust ["alarm",{"action":"cancel","target":{"kind":"all"}},true]
    "cancel all reminders" (heard): app ["reminder",{"action":"cancel","ask":true,"target":{"kind":"all"}},true] / rust ["reminder",{"action":"cancel","target":{"kind":"all"}},true]
    "cancel all timers" (heard): app ["timer",{"action":"cancel","ask":true,"target":{"kind":"all"}},true] / rust ["timer",{"action":"cancel","target":{"kind":"all"}},true]
    --
    
    
    failures:
        requests_are_read_as_the_app_reads_them
    
    test result: FAILED. 4 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 22.36s
    
    error: test failed, to rerun pass `-p beekeeper-core --test commands`
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success
    test hears_the_wake_phrase_and_nothing_in_silence ... FAILED
    
    failures:
    
    ---- word_times_count_from_the_first_audio_of_the_recogniser stdout ----
    
    thread 'word_times_count_from_the_first_audio_of_the_recogniser' (9996) panicked at crates\beekeeper-speech\tests\vosk.rs:90:10:
    libvosk: Library("LoadLibraryExW failed")
    
    ---- hears_the_wake_phrase_and_nothing_in_silence stdout ----
    
    thread 'hears_the_wake_phrase_and_nothing_in_silence' (7936) panicked at crates\beekeeper-speech\tests\vosk.rs:38:37:
    libvosk: Library("LoadLibraryExW failed")
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        hears_the_wake_phrase_and_nothing_in_silence
        word_times_count_from_the_first_audio_of_the_recogniser
    
    test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
    
    error: test failed, to rerun pass `-p beekeeper-speech --test vosk`

Unit tests: 0 of 36063 failed, 0 failing files or specs

End to end: 140 passed, 0 failed, 0 flaky, 2 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)

## verify:windows failures

No check failed.
