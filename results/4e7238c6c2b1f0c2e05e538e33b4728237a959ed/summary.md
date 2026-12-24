# Windows test of hive-all 5aa3ee2: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51635321256

- install: success
- typecheck: success
- unit: failure
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 4156 ms
-	971	231	300	300	171	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1362	150	150	100	122	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	633	209	209	100	149	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	951	-66	300	300	151	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	493	238	238	100	178	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1206	206	300	300	146	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1173	213	300	300	153	screenshot	Take a screenshot	D:\a\_temp\bench\said\16.wav
-	1007	187	187	80	147	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 151 and 178 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 5528 ms
wake: 79 ms of audio after the phrase, then 43 ms of work
122	-	-	-	-	64	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 61 ms of work
400	961	212	311	311	141	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 62 ms of work
401	611	210	210	111	139	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 60 ms of work
399	969	200	200	91	149	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 61 ms of work
400	1409	131	131	91	149	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 210 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 149 and 149 ms
cold start ms: setup 510, ready 698 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 36 | 31 | 31 | 36 | 37 | 100 |
| listening | 135 | 116 | 69 | 69 | 73 | 300 |
| silence waited | 302 | 260 | 163 | 185 | 211 | - |
| recognition | 53 | 87 | 124 | 129 | 118 | - |
| action | 48 | 15 | 5 | 6 | 6 | - |
| last word to action | 476 | 399 | 314 | 335 | 349 | 150 |
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success sherpa=success bundle=success latency=success listenbench=success
    cold start ms: setup 510, ready 698 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 36 | 31 | 31 | 36 | 37 | 100 |
    | listening | 135 | 116 | 69 | 69 | 73 | 300 |
    | silence waited | 302 | 260 | 163 | 185 | 211 | - |
    | recognition | 53 | 87 | 124 | 129 | 118 | - |
    | action | 48 | 15 | 5 | 6 | 6 | - |
    | last word to action | 476 | 399 | 314 | 335 | 349 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 4156 ms
    -	971	231	300	300	171	datetime	What time is it?
    -	1362	150	150	100	122	open-website	Open YouTube in Brave Browser
    -	633	209	209	100	149	open-app	Open Notepad
    -	951	-66	300	300	151	timer	set a timer for five minutes
    -	493	238	238	100	178	volume	turn up the volume
    -	1206	206	300	300	146	weather	What's the weather today?
    -	1173	213	300	300	153	screenshot	Take a screenshot
    -	1007	187	187	80	147	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 151 and 178 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 5528 ms
    wake: 79 ms of audio after the phrase, then 43 ms of work
    122	-	-	-	-	64	-	
    wake: 339 ms of audio after the phrase, then 61 ms of work
    400	961	212	311	311	141	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 62 ms of work
    401	611	210	210	111	139	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 60 ms of work
    399	969	200	200	91	149	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 61 ms of work
    400	1409	131	131	91	149	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 210 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 149 and 149 ms
    webview fake microphone: False
    latency: setup 510
    latency: ready 698
    latency: start hotkey
    latency: shown 36
    latency: listening 135
    latency: listening 192
    latency: heard 1509
    latency: words 1512
    latency: decoded 1556
    latency: ended-Soon-behind0 1559
    latency: recognized 1562
    latency: asked 1635
    latency: zone 1637
    latency: acted 1683
    latency: start hotkey
    latency: shown 31
    latency: listening 116
    latency: listening 187
    latency: heard 1448
    latency: words 1458
    latency: decoded 1526
    latency: ended-Soon-behind0 1530
    latency: recognized 1535
    latency: asked 1572
    latency: zone 1575
    latency: acted 1587
    latency: start hotkey
    latency: shown 31
    latency: listening 69
    latency: listening 115
    test what_is_said_is_typed_once_into_the_window_with_the_keyboard has been running for over 60 seconds
    dictation test, 421.162156s: stuck: ending the app and the test
    error: test failed, to rerun pass `-p beekeeper-app --test windows_dictation`
         Running unittests src\lib.rs (target\debug\build\beekeeper-core/afaf4a1bceb7bf30\out\beekeeper_core-afaf4a1bceb7bf30.exe)
    
    running 18 tests
    test arrange::tests::halves_thirds_tiles_and_the_next_monitor_cover_the_work_area_exactly ... ok
    test commands::this_pc::tests::a_request_about_this_pc_is_kept_from_the_web ... ok
    test commands::this_pc::tests::an_explicit_read_of_a_file_stays_on_this_pc ... ok
    test commands::this_pc::tests::a_path_of_macos_or_linux_stays_on_this_pc ... ok
    test commands::this_pc::tests::a_pasted_error_is_asked_about_and_keeps_nothing_until_a_file_is_to_be_read ... ok
    test commands::this_pc::tests::words_beyond_ascii_are_read_too ... ok
    test commands::web::tests::a_caret_in_a_path_stays ...

Unit tests: 2 of 36774 failed, 1 failing files or specs

End to end: 153 passed, 0 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## tests/unit/main/assistant/assistantService.test.ts (unit, 2 failing)
- a request for the Queen keeps "mere documents mein payroll search karo" from the web and the models: AssertionError: expected { kind: 'status', id: 'id-1', …(5) } to match object { Object (title) } | (6 matching properties omitted from actual) | at Proxy.<anonymous> (file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/index.CZzC1gGg.js:1764:10) | at Proxy.<anonymous> (file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/index.CZzC1gGg.js:1656:14) | at Proxy.methodWrapper (file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/chai/index.js:1737:25) | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/assistant/assistantService.test.ts:2098:31
- a request for the Queen keeps "मेरे डाउनलोड में payslip ढूंढो" from the web and the models: AssertionError: expected { kind: 'status', id: 'id-1', …(5) } to match object { Object (title) } | (6 matching properties omitted from actual) | at Proxy.<anonymous> (file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/index.CZzC1gGg.js:1764:10) | at Proxy.<anonymous> (file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/index.CZzC1gGg.js:1656:14) | at Proxy.methodWrapper (file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/chai/index.js:1737:25) | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/assistant/assistantService.test.ts:2098:31

## verify:windows failures

No check failed.
