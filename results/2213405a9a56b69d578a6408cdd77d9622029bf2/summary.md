# Windows test of hive-all 734892e: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51509065729

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
| ms | first | after idle | warm | budget |
|---|---|---|---|---|
| bar shown | 54 | 26 | - | 100 |
| listening | - | - | - | 300 |
| silence waited | - | - | - | - |
| recognition | - | - | - | - |
| action | - | - | - | - |
| end of speech to action | - | - | - | 700 |
- Linux: present=yes pages=success contract=failure clippy=success test=failure build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped
    test requests_are_read_as_the_app_reads_them ... FAILED
    
    failures:
    
    ---- requests_are_read_as_the_app_reads_them stdout ----
    
    thread 'requests_are_read_as_the_app_reads_them' (6045) panicked at crates/beekeeper-core/tests/commands.rs:91:5:
    16 of 9474 wrong:
    "Open Microsoft Edge and search Mumbai local train timings": app ["web-search",{"browser":"edge","engine":"bing","query":"mumbai local train timings"},true] / rust ["web-search",{"engine":"bing","query":"mumbai local train timings"},true]
    "Open Microsoft Edge and search Mumbai local train timings" (heard): app ["web-search",{"browser":"edge","engine":"bing","query":"mumbai local train timings"},true] / rust ["web-search",{"engine":"bing","query":"mumbai local train timings"},true]
    "open chrome and search cats": app ["web-search",{"browser":"chrome","engine":"google","query":"cats"},true] / rust ["web-search",{"engine":"google","query":"cats"},true]
    "open chrome and search cats" (heard): app ["web-search",{"browser":"chrome","engine":"google","query":"cats"},true] / rust ["web-search",{"engine":"google","query":"cats"},true]
    "open chrome and search for cats on bing": app ["web-search",{"browser":"chrome","engine":"bing","query":"cats"},true] / rust ["web-search",{"engine":"bing","query":"cats"},true]
    "open chrome and search for cats on bing" (heard): app ["web-search",{"browser":"chrome","engine":"bing","query":"cats"},true] / rust ["web-search",{"engine":"bing","query":"cats"},true]
    "open chrome and search for cats on youtube": app ["youtube",{"browser":"chrome","query":"cats"},true] / rust ["youtube",{"query":"cats"},true]
    "open chrome and search for cats on youtube" (heard): app ["youtube",{"browser":"chrome","query":"cats"},true] / rust ["youtube",{"query":"cats"},true]
    "open chrome and search for songs and play them on youtube": app ["youtube",{"browser":"chrome","query":"songs and play them"},true] / rust ["youtube",{"query":"songs and play them"},true]
    "open chrome and search for songs and play them on youtube" (heard): app ["youtube",{"browser":"chrome","query":"songs and play them"},true] / rust ["youtube",{"query":"songs and play them"},true]
    "open edge and look up cats": app ["web-search",{"browser":"edge","engine":"bing","query":"cats"},true] / rust ["web-search",{"engine":"bing","query":"cats"},true]
    --
    
    
    failures:
        requests_are_read_as_the_app_reads_them
    
    test result: FAILED. 6 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 50.40s
    
    error: test failed, to rerun pass `-p beekeeper-core --test commands`
    total 25404
    drwxr-xr-x 2 runner runner     4096 Dec 14  2022 .
    drwxr-xr-x 4 runner runner     4096 Dec 24 04:29 ..
    -rwxr-xr-x 1 runner runner 25986496 Dec 14  2022 libvosk.so
    -rw-r--r-- 1 runner runner    12445 Dec 14  2022 vosk_api.h
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped latency=skipped
- Windows: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=success latency=success
    | ms | first | after idle | warm | budget |
    |---|---|---|---|---|
    | bar shown | 54 | 26 | - | 100 |
    | listening | - | - | - | 300 |
    | silence waited | - | - | - | - |
    | recognition | - | - | - | - |
    | action | - | - | - | - |
    | end of speech to action | - | - | - | 700 |
    latency: hotkey 0
    latency: shown 54
    latency: hotkey 0
    latency: shown 26
    app: Not in the Rust app yet: voice:listen

Unit tests: 0 of 36548 failed, 5 failing files or specs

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
