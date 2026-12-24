# Windows test of hive-all 108efc1: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/51565910581

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3038 ms
-	925	185	300	300	125	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1334	118	118	100	94	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	613	-207	177	100	117	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	915	-77	300	300	116	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	482	159	159	100	99	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1166	166	300	300	106	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1125	165	300	300	105	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	977	157	157	80	117	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 116 and 125 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3427 ms
wake: 79 ms of audio after the phrase, then 34 ms of work
113	-	-	-	-	74	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 45 ms of work
384	933	184	311	311	113	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 50 ms of work
389	610	176	176	111	105	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 55 ms of work
394	922	153	153	91	102	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 50 ms of work
389	1356	103	103	91	96	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 176 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 105 and 113 ms
cold start ms: setup 372, ready 506 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 22 | 13 | 18 | 21 | 21 | 100 |
| listening | 101 | 41 | 39 | 38 | 46 | 300 |
| silence waited | 185 | 268 | 165 | 163 | 160 | - |
| recognition | 84 | 85 | 156 | 152 | 152 | - |
| action | 143 | 7 | 5 | 10 | 2 | - |
| last word to action | 432 | 375 | 340 | 354 | 324 | 150 |
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success sherpa=success bundle=success latency=success listenbench=success
    cold start ms: setup 372, ready 506 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 22 | 13 | 18 | 21 | 21 | 100 |
    | listening | 101 | 41 | 39 | 38 | 46 | 300 |
    | silence waited | 185 | 268 | 165 | 163 | 160 | - |
    | recognition | 84 | 85 | 156 | 152 | 152 | - |
    | action | 143 | 7 | 5 | 10 | 2 | - |
    | last word to action | 432 | 375 | 340 | 354 | 324 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3038 ms
    -	925	185	300	300	125	datetime	What time is it?
    -	1334	118	118	100	94	open-website	Open YouTube in Brave Browser
    -	613	-207	177	100	117	open-app	Open Notepad
    -	915	-77	300	300	116	timer	set a timer for five minutes
    -	482	159	159	100	99	volume	turn up the volume
    -	1166	166	300	300	106	weather	What's the weather today?
    -	1125	165	300	300	105	screenshot	take a screenshot
    -	977	157	157	80	117	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 116 and 125 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3427 ms
    wake: 79 ms of audio after the phrase, then 34 ms of work
    113	-	-	-	-	74	-	
    wake: 339 ms of audio after the phrase, then 45 ms of work
    384	933	184	311	311	113	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 50 ms of work
    389	610	176	176	111	105	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 55 ms of work
    394	922	153	153	91	102	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 50 ms of work
    389	1356	103	103	91	96	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 176 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 105 and 113 ms
    webview fake microphone: False
    latency: setup 372
    latency: ready 506
    latency: start hotkey
    latency: shown 22
    latency: listening 101
    latency: listening 132
    latency: heard 1358
    latency: words 1366
    latency: recognized 1442
    latency: asked 1462
    latency: acted 1605
    latency: start hotkey
    latency: shown 13
    latency: listening 41
    latency: listening 130
    latency: heard 1381
    latency: words 1382
    latency: recognized 1466
    latency: asked 1481
    latency: acted 1488
    latency: start hotkey
    latency: shown 18
    latency: listening 39
    latency: listening 91
    latency: heard 1276
    latency: words 1278
    latency: recognized 1432
    latency: asked 1446
    latency: acted 1451
    latency: start hotkey
    test a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row ... FAILED
    
    failures:
    
    ---- a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row stdout ----
    
    thread 'a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row' (3096) panicked at crates\beekeeper-platform\tests\windows_scroll.rs:215:5:
    0 of 150: []
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row
    
    test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 16.82s
    
    error: test failed, to rerun pass `-p beekeeper-platform --test windows_scroll`
         Running tests\providers.rs (target\debug\build\beekeeper-platform/c1de103803dde78a\out\providers-c1de103803dde78a.exe)
         Running tests\screen.rs (target\debug\build\beekeeper-platform/7dedd3b32a715f44\out\screen-7dedd3b32a715f44.exe)
         Running tests\seal.rs (target\deb

Unit tests: 0 of 36649 failed, 0 failing files or specs

End to end: 152 passed, 0 failed, 1 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## e2e passed only on a retry (make these steady)
- scroll-capture.spec.ts: takes the whole of a web page with a sticky header and a fixed footer

## verify:windows failures

No check failed.
