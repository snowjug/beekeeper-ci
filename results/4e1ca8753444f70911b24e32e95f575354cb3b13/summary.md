# Windows test of hive-all 046dd29: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51405615879

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
- Linux: present=yes pages=success contract=failure clippy=success test=failure build=success photo=skipped vosk=success
    test requests_are_read_as_the_app_reads_them ... FAILED
    
    failures:
    
    ---- requests_are_read_as_the_app_reads_them stdout ----
    
    thread 'requests_are_read_as_the_app_reads_them' (5336) panicked at crates/beekeeper-core/tests/commands.rs:91:5:
    55 of 9184 wrong:
    "Close Notepad" (heard): app ["close-app",{"heard":true,"query":"notepad"},true] / rust ["close-app",{"query":"notepad"},true]
    "Close the calculator" (heard): app ["close-app",{"heard":true,"query":"calculator"},true] / rust ["close-app",{"query":"calculator"},true]
    "Exit Spotify" (heard): app ["close-app",{"heard":true,"query":"spotify"},true] / rust ["close-app",{"query":"spotify"},true]
    "Hey Beekeeper, close Notepad" (heard): app ["close-app",{"heard":true,"query":"notepad"},true] / rust ["close-app",{"query":"notepad"},true]
    "Kill Task Manager" (heard): app ["close-app",{"heard":true,"query":"task manager"},true] / rust ["close-app",{"query":"task manager"},true]
    "Quit Chrome" (heard): app ["close-app",{"heard":true,"query":"chrome"},true] / rust ["close-app",{"query":"chrome"},true]
    "Shut down Notepad" (heard): app ["close-app",{"heard":true,"query":"notepad"},true] / rust ["close-app",{"query":"notepad"},true]
    "cancel all alarms" (heard): app ["alarm",{"action":"cancel","ask":true,"target":{"kind":"all"}},true] / rust ["alarm",{"action":"cancel","target":{"kind":"all"}},true]
    "cancel all reminders" (heard): app ["reminder",{"action":"cancel","ask":true,"target":{"kind":"all"}},true] / rust ["reminder",{"action":"cancel","target":{"kind":"all"}},true]
    "cancel all timers" (heard): app ["timer",{"action":"cancel","ask":true,"target":{"kind":"all"}},true] / rust ["timer",{"action":"cancel","target":{"kind":"all"}},true]
    "capture this window": app ["screenshot",{"part":true},true] / rust ["screenshot",{},true]
    --
    
    
    failures:
        requests_are_read_as_the_app_reads_them
    
    test result: FAILED. 6 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 31.48s
    
    error: test failed, to rerun pass `-p beekeeper-core --test commands`
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success
    test hears_the_wake_phrase_and_nothing_in_silence ... FAILED
    
    failures:
    
    ---- word_times_count_from_the_first_audio_of_the_recogniser stdout ----
    
    thread 'word_times_count_from_the_first_audio_of_the_recogniser' (9136) panicked at crates\beekeeper-speech\tests\vosk.rs:90:10:
    libvosk: Library("LoadLibraryExW failed: The specified module could not be found. (os error 126) (D:/a/_temp/vosk/vosk-win64-0.3.45/libvosk.dll)")
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    ---- hears_the_wake_phrase_and_nothing_in_silence stdout ----
    
    thread 'hears_the_wake_phrase_and_nothing_in_silence' (5696) panicked at crates\beekeeper-speech\tests\vosk.rs:38:37:
    libvosk: Library("LoadLibraryExW failed: The specified module could not be found. (os error 126) (D:/a/_temp/vosk/vosk-win64-0.3.45/libvosk.dll)")
    
    
    failures:
        hears_the_wake_phrase_and_nothing_in_silence
        word_times_count_from_the_first_audio_of_the_recogniser
    
    test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
    
    error: test failed, to rerun pass `-p beekeeper-speech --test vosk`

Unit tests: 0 of 36154 failed, 1 failing files or specs

End to end: 138 passed, 1 failed, 1 flaky, 2 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)

## e2e passed only on a retry (make these steady)
- aa-trigger-shots.spec.ts: the listening glow is one soft light round the screen at 150%

## tests/e2e/scroll-capture.spec.ts (e2e, 1 failing)
- takes the whole of a text file in Notepad: Error: expect(locator).toBeVisible() failed | Locator: getByTestId('studio-tall') | Expected: visible | Error: strict mode violation: getByTestId('studio-tall') resolved to 2 elements: | 1) <div data-testid="studio-tall" class="h-full w-full overflow-x-hidden overflow-y-scroll">…</div> aka getByTestId('studio-tall').first() | 2) <div data-testid="studio-tall" class="h-full w-full overflow-x-hidden overflow-y-scroll">…</div> aka getByTestId('studio-tall').nth(1)

## verify:windows failures

No check failed.
