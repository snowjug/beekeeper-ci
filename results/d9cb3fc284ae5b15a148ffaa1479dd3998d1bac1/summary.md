# Windows test of hive-all 50abeda: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/51625605719

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3017 ms
-	932	192	300	300	132	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1335	121	121	100	95	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	618	-202	173	100	113	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	891	-75	300	300	106	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	485	170	170	100	110	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1166	166	300	300	106	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1119	159	300	300	99	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	976	156	156	80	116	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 110 and 132 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3735 ms
wake: 79 ms of audio after the phrase, then 34 ms of work
113	-	-	-	-	45	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 44 ms of work
383	905	156	311	311	85	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 45 ms of work
384	610	177	177	111	106	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 45 ms of work
384	918	149	149	91	98	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 52 ms of work
391	1367	121	121	91	107	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 177 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 106 and 107 ms
cold start ms: setup 380, ready 517 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 24 | 19 | 20 | 22 | 21 | 100 |
| listening | 99 | 76 | 47 | 45 | 41 | 300 |
| silence waited | 187 | 149 | 162 | 172 | 142 | - |
| recognition | 86 | 108 | 156 | 152 | 147 | - |
| action | 34 | 9 | 3 | 3 | 2 | - |
| last word to action | 325 | 282 | 332 | 340 | 301 | 150 |
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success sherpa=success bundle=success latency=success listenbench=success
    cold start ms: setup 380, ready 517 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 24 | 19 | 20 | 22 | 21 | 100 |
    | listening | 99 | 76 | 47 | 45 | 41 | 300 |
    | silence waited | 187 | 149 | 162 | 172 | 142 | - |
    | recognition | 86 | 108 | 156 | 152 | 147 | - |
    | action | 34 | 9 | 3 | 3 | 2 | - |
    | last word to action | 325 | 282 | 332 | 340 | 301 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3017 ms
    -	932	192	300	300	132	datetime	What time is it?
    -	1335	121	121	100	95	open-website	Open YouTube in Brave Browser
    -	618	-202	173	100	113	open-app	Open Notepad
    -	891	-75	300	300	106	timer	set a timer for five minutes
    -	485	170	170	100	110	volume	turn up the volume
    -	1166	166	300	300	106	weather	What's the weather today?
    -	1119	159	300	300	99	screenshot	take a screenshot
    -	976	156	156	80	116	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 110 and 132 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3735 ms
    wake: 79 ms of audio after the phrase, then 34 ms of work
    113	-	-	-	-	45	-	
    wake: 339 ms of audio after the phrase, then 44 ms of work
    383	905	156	311	311	85	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 45 ms of work
    384	610	177	177	111	106	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 45 ms of work
    384	918	149	149	91	98	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 52 ms of work
    391	1367	121	121	91	107	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 177 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 106 and 107 ms
    webview fake microphone: False
    latency: setup 380
    latency: ready 517
    latency: start hotkey
    latency: shown 24
    latency: listening 99
    latency: listening 122
    latency: heard 1358
    latency: words 1360
    latency: decoded 1439
    latency: ended-Soon-behind0 1444
    latency: recognized 1444
    latency: asked 1462
    latency: zone 1462
    latency: acted 1496
    latency: start hotkey
    latency: shown 19
    latency: listening 76
    latency: listening 89
    latency: heard 1297
    latency: words 1306
    latency: decoded 1402
    latency: ended-Soon-behind0 1404
    latency: recognized 1405
    latency: asked 1421
    latency: zone 1423
    latency: acted 1430
    latency: start hotkey
    latency: shown 20
    latency: listening 47
    latency: listening 96
    test what_is_said_is_typed_once_into_the_window_with_the_keyboard has been running for over 60 seconds
    dictation test, 422.0176575s: stuck: ending the app and the test
    error: test failed, to rerun pass `-p beekeeper-app --test windows_dictation`
         Running unittests src\lib.rs (target\debug\build\beekeeper-core/afaf4a1bceb7bf30\out\beekeeper_core-afaf4a1bceb7bf30.exe)
    
    running 18 tests
    test arrange::tests::halves_thirds_tiles_and_the_next_monitor_cover_the_work_area_exactly ... ok
    test commands::this_pc::tests::a_request_about_this_pc_is_kept_from_the_web ... ok
    test commands::this_pc::tests::an_explicit_read_of_a_file_stays_on_this_pc ... ok
    test commands::this_pc::tests::a_path_of_macos_or_linux_stays_on_this_pc ... ok
    test commands::this_pc::tests::a_pasted_error_is_asked_about_and_keeps_nothing_until_a_file_is_to_be_read ... ok
    test commands::this_pc::tests::words_beyond_ascii_are_read_too ... ok
    test commands::web::tests::a_caret_in_a_path_stays ... ok
    t

Unit tests: 0 of 36706 failed, 0 failing files or specs

End to end: 153 passed, 0 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## verify:windows failures

No check failed.
