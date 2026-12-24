# Windows test of hive-all 7ba8f3a: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/51595284411

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3310 ms
-	935	195	300	300	135	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1338	112	112	100	98	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	620	-200	167	100	107	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	913	-83	300	300	113	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	479	178	178	100	118	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1161	161	300	300	101	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1131	171	300	300	111	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	979	159	159	80	119	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 113 and 135 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3643 ms
wake: 79 ms of audio after the phrase, then 34 ms of work
113	-	-	-	-	46	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 44 ms of work
383	928	179	311	311	108	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 44 ms of work
383	611	182	182	111	111	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 45 ms of work
384	936	167	167	91	116	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 46 ms of work
385	1359	110	110	91	99	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 182 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 111 and 116 ms
cold start ms: setup 389, ready 515 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 23 | 20 | 21 | 22 | 19 | 100 |
| listening | 101 | 74 | 45 | 40 | 67 | 300 |
| silence waited | 183 | 157 | 172 | 168 | 154 | - |
| recognition | 88 | 113 | 151 | 150 | 154 | - |
| action | 40 | 9 | 4 | 3 | 3 | - |
| last word to action | 338 | 308 | 337 | 331 | 320 | 150 |
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success sherpa=success bundle=success latency=success listenbench=success
    cold start ms: setup 389, ready 515 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 23 | 20 | 21 | 22 | 19 | 100 |
    | listening | 101 | 74 | 45 | 40 | 67 | 300 |
    | silence waited | 183 | 157 | 172 | 168 | 154 | - |
    | recognition | 88 | 113 | 151 | 150 | 154 | - |
    | action | 40 | 9 | 4 | 3 | 3 | - |
    | last word to action | 338 | 308 | 337 | 331 | 320 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3310 ms
    -	935	195	300	300	135	datetime	What time is it?
    -	1338	112	112	100	98	open-website	Open YouTube in Brave Browser
    -	620	-200	167	100	107	open-app	Open Notepad
    -	913	-83	300	300	113	timer	set a timer for five minutes
    -	479	178	178	100	118	volume	turn up the volume
    -	1161	161	300	300	101	weather	What's the weather today?
    -	1131	171	300	300	111	screenshot	take a screenshot
    -	979	159	159	80	119	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 113 and 135 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3643 ms
    wake: 79 ms of audio after the phrase, then 34 ms of work
    113	-	-	-	-	46	-	
    wake: 339 ms of audio after the phrase, then 44 ms of work
    383	928	179	311	311	108	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 44 ms of work
    383	611	182	182	111	111	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 45 ms of work
    384	936	167	167	91	116	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 46 ms of work
    385	1359	110	110	91	99	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 182 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 111 and 116 ms
    webview fake microphone: False
    latency: setup 389
    latency: ready 515
    latency: start hotkey
    latency: shown 23
    latency: listening 101
    latency: listening 129
    latency: heard 1356
    latency: words 1363
    latency: decoded 1441
    latency: ended-Soon-behind179 1443
    latency: recognized 1444
    latency: asked 1471
    latency: zone 1473
    latency: acted 1511
    latency: start hotkey
    latency: shown 20
    latency: listening 74
    latency: listening 133
    latency: heard 1303
    latency: words 1304
    latency: decoded 1413
    latency: ended-Soon-behind178 1415
    latency: recognized 1416
    latency: asked 1445
    latency: zone 1446
    latency: acted 1454
    latency: start hotkey
    latency: shown 21
    latency: listening 45
    latency: listening 97
    test a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row ... FAILED
    
    failures:
    
    ---- a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row stdout ----
    
    thread 'a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row' (3992) panicked at crates\beekeeper-platform\tests\windows_scroll.rs:218:5:
    0 of 150: []
    1024x3696 read: ["Crop { x: 0, y: 0, width: 900, height: 900 } x2.00: 177 lines", "beekeeper-rust-scroll-1932.txt - notepad", "ile edit format view help", "bright delta", "of", "ise:", "eel", "row", "cedar harbor", "of", "ise:", "ee2", "row", "delta cedar", "of", "ise:", "ee3", "row", "ember falcon", "of", "ise:", "04", "row", "falcon bright", "of", "ise:", "ees", "row", "harbor ember", "of"]
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row
    
    test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 m

Unit tests: 0 of 36691 failed, 0 failing files or specs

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
