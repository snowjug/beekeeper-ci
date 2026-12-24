# Windows test of hive-all 82449bb: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/51585442690

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3153 ms
-	908	168	300	300	108	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1343	109	109	100	103	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	615	-205	174	100	114	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	901	-81	300	300	106	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	481	179	179	100	119	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1167	167	300	300	107	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1136	176	300	300	116	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	969	149	149	80	109	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 109 and 119 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3458 ms
wake: 79 ms of audio after the phrase, then 34 ms of work
113	-	-	-	-	52	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 45 ms of work
384	927	178	311	311	107	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 45 ms of work
384	610	182	182	111	111	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 46 ms of work
385	939	170	170	91	119	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 57 ms of work
396	1359	108	108	91	99	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 182 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 111 and 119 ms
cold start ms: setup 403, ready 531 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 23 | 23 | 21 | 19 | 24 | 100 |
| listening | 105 | 79 | 44 | 40 | 46 | 300 |
| silence waited | 186 | 157 | 167 | 170 | 173 | - |
| recognition | 83 | 101 | 156 | 146 | 149 | - |
| action | 28 | 8 | 3 | 2 | 3 | - |
| last word to action | 322 | 293 | 340 | 329 | 336 | 150 |
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success sherpa=success bundle=success latency=success listenbench=success
    cold start ms: setup 403, ready 531 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 23 | 23 | 21 | 19 | 24 | 100 |
    | listening | 105 | 79 | 44 | 40 | 46 | 300 |
    | silence waited | 186 | 157 | 167 | 170 | 173 | - |
    | recognition | 83 | 101 | 156 | 146 | 149 | - |
    | action | 28 | 8 | 3 | 2 | 3 | - |
    | last word to action | 322 | 293 | 340 | 329 | 336 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3153 ms
    -	908	168	300	300	108	datetime	What time is it?
    -	1343	109	109	100	103	open-website	Open YouTube in Brave Browser
    -	615	-205	174	100	114	open-app	Open Notepad
    -	901	-81	300	300	106	timer	set a timer for five minutes
    -	481	179	179	100	119	volume	turn up the volume
    -	1167	167	300	300	107	weather	What's the weather today?
    -	1136	176	300	300	116	screenshot	take a screenshot
    -	969	149	149	80	109	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 109 and 119 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3458 ms
    wake: 79 ms of audio after the phrase, then 34 ms of work
    113	-	-	-	-	52	-	
    wake: 339 ms of audio after the phrase, then 45 ms of work
    384	927	178	311	311	107	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 45 ms of work
    384	610	182	182	111	111	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 46 ms of work
    385	939	170	170	91	119	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 57 ms of work
    396	1359	108	108	91	99	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 182 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 111 and 119 ms
    webview fake microphone: False
    latency: setup 403
    latency: ready 531
    latency: start hotkey
    latency: shown 23
    latency: listening 105
    latency: listening 131
    latency: heard 1363
    latency: words 1364
    latency: zone 1365
    latency: recognized 1446
    latency: asked 1471
    latency: zone 1472
    latency: acted 1499
    latency: start hotkey
    latency: shown 23
    latency: listening 79
    latency: listening 135
    latency: heard 1308
    latency: words 1309
    latency: zone 1311
    latency: recognized 1409
    latency: asked 1436
    latency: zone 1437
    latency: acted 1444
    latency: start hotkey
    latency: shown 21
    latency: listening 44
    latency: listening 101
    latency: heard 1283
    latency: words 1285
    test a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row ... FAILED
    
    failures:
    
    ---- a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row stdout ----
    
    thread 'a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row' (8360) panicked at crates\beekeeper-platform\tests\windows_scroll.rs:218:5:
    0 of 150: []
    1024x3696 read: ["Crop { x: 0, y: 0, width: 900, height: 900 } x2.00: 177 lines", "beekeeper-rust-scroll-4260.txt - notepad", "file edit format view help", "bright delta", "of", "row", "eel", "ise:", "of", "cedar harbor", "row", "ee2", "ise:", "of", "delta cedar", "row", "ee3", "ise:", "of", "ember falcon", "row", "04", "ise:", "of", "falcon bright", "row", "ees", "ise:", "of", "harbor ember"]
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        a_long_file_in_notepad_is_scrolled_into_one_picture_with_every_row
    
    test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished

Unit tests: 0 of 36680 failed, 0 failing files or specs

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
