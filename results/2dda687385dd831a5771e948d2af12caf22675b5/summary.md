# Windows test of hive-all d9b3a1e: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51575755014

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3189 ms
-	929	189	300	300	129	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1327	131	131	100	87	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	603	-217	152	100	92	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	883	-94	300	300	93	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	465	158	158	100	98	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1157	157	300	300	97	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1120	160	300	300	100	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	947	127	127	80	87	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 97 and 129 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 4009 ms
wake: 79 ms of audio after the phrase, then 41 ms of work
120	-	-	-	-	70	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 86 ms of work
425	946	197	311	311	126	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 80 ms of work
419	613	190	190	111	119	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 67 ms of work
406	910	141	141	91	90	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 62 ms of work
401	1384	111	111	91	124	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 190 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 124 and 126 ms
cold start ms: setup 419, ready 572 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 26 | 22 | 25 | 20 | 24 | 100 |
| listening | 116 | 79 | 66 | 45 | 46 | 300 |
| silence waited | 337 | 326 | 156 | 168 | 172 | - |
| recognition | 727 | 1147 | 156 | 159 | 152 | - |
| action | 24 | 9 | 5 | 3 | 8 | - |
| last word to action | 1256 | 1540 | 356 | 363 | 364 | 150 |
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success sherpa=success bundle=success latency=success listenbench=success
    cold start ms: setup 419, ready 572 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 26 | 22 | 25 | 20 | 24 | 100 |
    | listening | 116 | 79 | 66 | 45 | 46 | 300 |
    | silence waited | 337 | 326 | 156 | 168 | 172 | - |
    | recognition | 727 | 1147 | 156 | 159 | 152 | - |
    | action | 24 | 9 | 5 | 3 | 8 | - |
    | last word to action | 1256 | 1540 | 356 | 363 | 364 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3189 ms
    -	929	189	300	300	129	datetime	What time is it?
    -	1327	131	131	100	87	open-website	Open YouTube in Brave Browser
    -	603	-217	152	100	92	open-app	Open Notepad
    -	883	-94	300	300	93	timer	set a timer for five minutes
    -	465	158	158	100	98	volume	turn up the volume
    -	1157	157	300	300	97	weather	What's the weather today?
    -	1120	160	300	300	100	screenshot	take a screenshot
    -	947	127	127	80	87	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 97 and 129 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 4009 ms
    wake: 79 ms of audio after the phrase, then 41 ms of work
    120	-	-	-	-	70	-	
    wake: 339 ms of audio after the phrase, then 86 ms of work
    425	946	197	311	311	126	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 80 ms of work
    419	613	190	190	111	119	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 67 ms of work
    406	910	141	141	91	90	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 62 ms of work
    401	1384	111	111	91	124	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 190 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 124 and 126 ms
    webview fake microphone: False
    latency: setup 419
    latency: ready 572
    latency: start hotkey
    latency: shown 26
    latency: listening 116
    latency: listening 166
    latency: heard 1525
    latency: words 1527
    latency: zone 1529
    latency: recognized 2252
    latency: asked 2420
    latency: zone 2421
    latency: acted 2444
    latency: start hotkey
    latency: shown 22
    latency: listening 79
    latency: listening 149
    latency: heard 1477
    latency: words 1479
    latency: zone 1480
    latency: recognized 2624
    latency: asked 2682
    latency: zone 2683
    latency: acted 2691
    latency: start hotkey
    latency: shown 25
    latency: listening 66
    latency: listening 110
    latency: heard 1294
    latency: words 1296
    test a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row ... FAILED
    
    failures:
    
    ---- a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row stdout ----
    
    thread 'a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row' (888) panicked at crates\beekeeper-platform\tests\windows_scroll.rs:215:5:
    0 of 150: []
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row
    
    test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 16.72s
    
    error: test failed, to rerun pass `-p beekeeper-platform --test windows_scroll`
         Running tests\providers.rs (target\debug\build\beekeeper-platform/c1de103803dde78a\out\providers-c1de103803dde78a.exe)
         Running tests\screen.rs (target\debug\build\beekeeper-platform/7dedd3b32a715f44\out\screen-7dedd3b32a715f44.exe)
         Running tests\seal.rs (target\debug\build\beek

Unit tests: 0 of 36661 failed, 1 failing files or specs

End to end: 152 passed, 1 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## tests/e2e/scroll-capture.spec.ts (e2e, 1 failing)
- takes the whole of a web page with a sticky header and a fixed footer: Error: expect(locator).toBeVisible() failed | Locator: getByTestId('studio-tall') | Expected: visible | Error: Target page, context or browser has been closed | Call log: | - Expect "toBeVisible" getByTestId('studio-tall') with timeout 15000ms

## verify:windows failures

No check failed.
