# Windows test of hive-all 0e4c106: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/51615537326

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 2489 ms
-	892	152	300	300	92	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1306	96	100	100	66	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	601	-219	131	100	71	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	867	-90	300	300	81	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	460	139	139	100	79	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1134	134	300	300	74	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1096	136	300	300	76	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	931	111	111	80	71	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 76 and 92 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 2841 ms
wake: 79 ms of audio after the phrase, then 28 ms of work
107	-	-	-	-	30	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 39 ms of work
378	875	126	311	311	55	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 45 ms of work
384	595	135	135	111	64	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 44 ms of work
383	889	120	120	91	69	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 41 ms of work
380	1339	88	91	91	79	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 135 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 69 and 79 ms
cold start ms: setup 413, ready 534 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 21 | 48 | 58 | 37 | 29 | 100 |
| listening | 100 | 102 | 94 | 65 | 65 | 300 |
| silence waited | 113 | 100 | 98 | 108 | 105 | - |
| recognition | 159 | 173 | 181 | 192 | 178 | - |
| action | 25 | 13 | 4 | 36 | 4 | - |
| last word to action | 310 | 298 | 292 | 363 | 295 | 150 |
- Linux: present=yes pages=success contract=success clippy=failure test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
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
    cold start ms: setup 413, ready 534 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 21 | 48 | 58 | 37 | 29 | 100 |
    | listening | 100 | 102 | 94 | 65 | 65 | 300 |
    | silence waited | 113 | 100 | 98 | 108 | 105 | - |
    | recognition | 159 | 173 | 181 | 192 | 178 | - |
    | action | 25 | 13 | 4 | 36 | 4 | - |
    | last word to action | 310 | 298 | 292 | 363 | 295 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 2489 ms
    -	892	152	300	300	92	datetime	What time is it?
    -	1306	96	100	100	66	open-website	Open YouTube in Brave Browser
    -	601	-219	131	100	71	open-app	Open Notepad
    -	867	-90	300	300	81	timer	set a timer for five minutes
    -	460	139	139	100	79	volume	turn up the volume
    -	1134	134	300	300	74	weather	What's the weather today?
    -	1096	136	300	300	76	screenshot	take a screenshot
    -	931	111	111	80	71	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 76 and 92 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 2841 ms
    wake: 79 ms of audio after the phrase, then 28 ms of work
    107	-	-	-	-	30	-	
    wake: 339 ms of audio after the phrase, then 39 ms of work
    378	875	126	311	311	55	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 45 ms of work
    384	595	135	135	111	64	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 44 ms of work
    383	889	120	120	91	69	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 41 ms of work
    380	1339	88	91	91	79	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 135 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 69 and 79 ms
    webview fake microphone: False
    latency: setup 413
    latency: ready 534
    latency: start hotkey
    latency: shown 21
    latency: listening 100
    latency: listening 123
    latency: heard 1285
    latency: words 1301
    latency: decoded 1440
    latency: ended-Soon-behind0 1443
    latency: recognized 1444
    latency: asked 1457
    latency: zone 1461
    latency: acted 1482
    latency: start hotkey
    latency: shown 48
    latency: listening 102
    latency: listening 109
    latency: heard 1274
    latency: words 1288
    latency: decoded 1441
    latency: ended-Soon-behind0 1444
    latency: recognized 1447
    latency: asked 1459
    latency: zone 1466
    latency: acted 1472
    latency: start hotkey
    latency: shown 58
    latency: listening 94
    latency: listening 104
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
         Running tests\windows_capture.rs (target\debug\build\beekeeper-app/6e7834371d90f297\out\windows_capture-6e7834371d90f297.exe)
         Running tests\windows_dictation.rs (target\debug\build\beekeeper-app/b6f279e6361bb72f\out\windows_dictation-b6f279e6361bb72f.exe)
    test what_is_said_is_typed_once_into_the_window_with_t

Unit tests: 0 of 36705 failed, 0 failing files or specs

End to end: 152 passed, 0 failed, 1 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## e2e passed only on a retry (make these steady)
- studio.spec.ts: Pin opens a window of its own that outlives the Studio and answers to the mouse

## verify:windows failures

No check failed.
