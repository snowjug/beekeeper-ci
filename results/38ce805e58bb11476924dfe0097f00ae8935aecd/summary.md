# Windows test of hive-all 77f35a4: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/51605330830

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3948 ms
-	961	221	300	300	161	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1363	140	140	100	123	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	629	203	203	100	143	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	958	-68	300	300	167	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	495	206	206	100	146	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1207	207	300	300	147	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1169	209	300	300	149	screenshot	Take a screenshot	D:\a\_temp\bench\said\16.wav
-	1018	198	198	80	158	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 149 and 167 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 5221 ms
wake: 79 ms of audio after the phrase, then 41 ms of work
120	-	-	-	-	61	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 60 ms of work
399	978	229	311	311	158	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 56 ms of work
395	623	226	226	111	155	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 62 ms of work
401	967	198	198	91	147	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 55 ms of work
394	1382	128	128	91	122	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 226 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 155 and 158 ms
cold start ms: setup 492, ready 680 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 35 | 33 | 38 | 31 | 31 | 100 |
| listening | 133 | 93 | 90 | 65 | 61 | 300 |
| silence waited | 265 | 194 | 178 | 216 | 183 | - |
| recognition | 98 | 79 | 133 | 120 | 129 | - |
| action | 54 | 13 | 6 | 6 | 8 | - |
| last word to action | 446 | 323 | 329 | 359 | 342 | 150 |
- Linux: present=yes pages=success contract=success clippy=failure test=failure build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
    error: unnecessary closure used with `bool::then`
       --> crates/beekeeper-core/src/scroll/stitch.rs:174:5
        |
    174 |     (rows >= enough).then(|| total / rows as f64)
        |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
        |
        = help: for further information visit https://clippy.rust-lang.org/rust-1.101.0/index.html#unnecessary_lazy_evaluations
        = note: `-D clippy::unnecessary-lazy-evaluations` implied by `-D warnings`
        = help: to override `-D warnings` add `#[allow(clippy::unnecessary_lazy_evaluations)]`
    --
    error: could not compile `beekeeper-core` (lib) due to 1 previous error
    warning: build failed, waiting for other jobs to finish...
    test a_server_that_loads_can_be_stopped ... ok
    
    failures:
    
    ---- the_server_is_waited_for_on_its_own_port_and_ended_with_it stdout ----
    
    thread 'the_server_is_waited_for_on_its_own_port_and_ended_with_it' (13353) panicked at crates/beekeeper-platform/tests/llm_server.rs:95:57:
    called `Result::unwrap()` on an `Err` value: Os { code: 26, kind: ExecutableFileBusy, message: "Text file busy" }
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        the_server_is_waited_for_on_its_own_port_and_ended_with_it
    
    test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.50s
    
    error: test failed, to rerun pass `-p beekeeper-platform --test llm_server`
         Running tests/apps.rs (target/debug/build/beekeeper-platform/f1847efbcd81d1a4/out/apps-f1847efbcd81d1a4)
         Running tests/benchmark.rs (target/debug/build/beekeeper-platform/1f04dd423b9a2f10/out/benchmark-1f04dd423b9a2f10)
         Running tests/browsers.rs (target/debug/build/beekeeper-platform/41f447e4751d70d7/out/browsers-41f447e4751d70d7)
         Running tests/documents.rs (target/debug/build/beekeeper-platform/5d0a413169a4273d/out/documents-5d0a413169a4273d)
         Running tests/keys.rs (target/debug/build/beekeeper-platform/9c536c473f54e3d3/out/keys-9c536c473f54e3d3)
         Running tests/llm_server.rs (target/debug/build/beekeeper-platform/5304d820fdfabef1/out/llm_server-5304d820fdfabef1)
        the_server_is_waited_for_on_its_own_port_and_ended_with_it
    
    test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.50s
    
    error: test failed, to rerun pass `-p beekeeper-platform --test llm_server`
    total 25404
    drwxr-xr-x 2 runner runner     4096 Dec 14  2022 .
    drwxr-xr-x 4 runner runner     4096 Dec 24 14:33 ..
    -rwxr-xr-x 1 runner runner 25986496 Dec 14  2022 libvosk.so
    -rw-r--r-- 1 runner runner    12445 Dec 14  2022 vosk_api.h
- macOS: present=yes pages=success contract=skipped clippy=failure test=success build=success photo=success vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
    error: unnecessary closure used with `bool::then`
       --> crates/beekeeper-core/src/scroll/stitch.rs:174:5
        |
    174 |     (rows >= enough).then(|| total / rows as f64)
        |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
        |
        = help: for further information visit https://clippy.rust-lang.org/rust-1.101.0/index.html#unnecessary_lazy_evaluations
        = note: `-D clippy::unnecessary-lazy-evaluations` implied by `-D warnings`
        = help: to override `-D warnings` add `#[allow(clippy::unnecessary_lazy_evaluations)]`
    --
    error: could not compile `beekeeper-core` (lib) due to 1 previous error
    warning: build failed, waiting for other jobs to finish...
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=failure test=failure build=success photo=success vosk=success sherpa=success bundle=success latency=success listenbench=success
    cold start ms: setup 492, ready 680 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 35 | 33 | 38 | 31 | 31 | 100 |
    | listening | 133 | 93 | 90 | 65 | 61 | 300 |
    | silence waited | 265 | 194 | 178 | 216 | 183 | - |
    | recognition | 98 | 79 | 133 | 120 | 129 | - |
    | action | 54 | 13 | 6 | 6 | 8 | - |
    | last word to action | 446 | 323 | 329 | 359 | 342 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3948 ms
    -	961	221	300	300	161	datetime	What time is it?
    -	1363	140	140	100	123	open-website	Open YouTube in Brave Browser
    -	629	203	203	100	143	open-app	Open Notepad
    -	958	-68	300	300	167	timer	set a timer for five minutes
    -	495	206	206	100	146	volume	turn up the volume
    -	1207	207	300	300	147	weather	What's the weather today?
    -	1169	209	300	300	149	screenshot	Take a screenshot
    -	1018	198	198	80	158	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 149 and 167 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 5221 ms
    wake: 79 ms of audio after the phrase, then 41 ms of work
    120	-	-	-	-	61	-	
    wake: 339 ms of audio after the phrase, then 60 ms of work
    399	978	229	311	311	158	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 56 ms of work
    395	623	226	226	111	155	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 62 ms of work
    401	967	198	198	91	147	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 55 ms of work
    394	1382	128	128	91	122	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 226 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 155 and 158 ms
    webview fake microphone: False
    latency: setup 492
    latency: ready 680
    latency: start hotkey
    latency: shown 35
    latency: listening 133
    latency: listening 168
    latency: heard 1470
    latency: words 1485
    latency: decoded 1562
    latency: ended-Soon-behind0 1566
    latency: recognized 1568
    latency: asked 1597
    latency: zone 1600
    latency: acted 1651
    latency: start hotkey
    latency: shown 33
    latency: listening 93
    latency: listening 157
    latency: heard 1359
    latency: words 1361
    latency: decoded 1433
    latency: ended-Soon-behind0 1437
    latency: recognized 1438
    latency: asked 1475
    latency: zone 1477
    latency: acted 1488
    latency: start hotkey
    latency: shown 38
    latency: listening 90
    latency: listening 131
    error: unnecessary closure used with `bool::then`
       --> crates\beekeeper-core\src\scroll\stitch.rs:174:5
        |
    174 |     (rows >= enough).then(|| total / rows as f64)
        |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
        |
        = help: for further information visit https://clippy.rust-lang.org/rust-1.101.0/index.html#unnecessary_lazy_evaluations
        = note: `-D clippy::unnecessary-lazy-evaluations` implied by `-D warnings`
        = help: to override `-D warnings` add `#[allow(clippy::unnecessary_lazy_evaluations)]`
    --
    error: could not compile `beekeeper-core` (lib) due to 1 previous error
    warning: build failed, waiting for other jobs to finish...
         Running tests\seal.rs (target\debug\build\beekeeper-platform/cf6cc65d44d62623\out\seal-cf6cc65d44d62623.exe)
         Running tests\takeover.rs (target\debug\build\beekeeper-platform/c41d71c62d7e6902\out\takeover-c41d71c62d7e6902.exe)
         Running tests\windows_actions.rs (target\debug\build\beekeeper-p

Unit tests: 0 of 36700 failed, 0 failing files or specs

End to end: 153 passed, 0 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## verify:windows failures

No check failed.
