# Windows test of hive-all 0c9e7e1: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/51555834684

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 4412 ms
-	953	213	300	300	153	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1361	118	118	100	121	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	621	169	300	300	109	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	927	-81	300	300	127	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	473	184	184	100	124	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1187	187	300	300	127	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1149	189	300	300	129	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	977	157	157	80	117	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 127 and 153 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 4757 ms
442	914	164	310	310	94	datetime	What time is it?	D:\a\_temp\bench\woken\10.wav
445	616	182	310	310	113	open-app	Open notepad	D:\a\_temp\bench\woken\11.wav
446	938	168	168	90	118	volume	mute the volume	D:\a\_temp\bench\woken\12.wav
443	1367	101	101	90	107	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\13.wav
4 commands, median and p90: last word to decision 310 and 310 ms; of it, silence waited for 310 and 310 ms; longest decode 113 and 118 ms
| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 25 | 18 | 19 | 22 | 18 | 100 |
| listening | 107 | 89 | 49 | 48 | 58 | 300 |
| silence waited | 204 | 166 | 134 | 138 | 169 | - |
| recognition | 66 | 92 | 148 | 150 | 151 | - |
| action | 353 | 7 | 6 | 5 | 3 | - |
| last word to action | 650 | 291 | 302 | 305 | 338 | 150 |
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success sherpa=success bundle=success latency=success listenbench=success
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 25 | 18 | 19 | 22 | 18 | 100 |
    | listening | 107 | 89 | 49 | 48 | 58 | 300 |
    | silence waited | 204 | 166 | 134 | 138 | 169 | - |
    | recognition | 66 | 92 | 148 | 150 | 151 | - |
    | action | 353 | 7 | 6 | 5 | 3 | - |
    | last word to action | 650 | 291 | 302 | 305 | 338 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 4412 ms
    -	953	213	300	300	153	datetime	What time is it?
    -	1361	118	118	100	121	open-website	Open YouTube in Brave Browser
    -	621	169	300	300	109	open-app	Open Notepad
    -	927	-81	300	300	127	timer	set a timer for five minutes
    -	473	184	184	100	124	volume	turn up the volume
    -	1187	187	300	300	127	weather	What's the weather today?
    -	1149	189	300	300	129	screenshot	take a screenshot
    -	977	157	157	80	117	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 127 and 153 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 4757 ms
    442	914	164	310	310	94	datetime	What time is it?
    445	616	182	310	310	113	open-app	Open notepad
    446	938	168	168	90	118	volume	mute the volume
    443	1367	101	101	90	107	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 310 and 310 ms; of it, silence waited for 310 and 310 ms; longest decode 113 and 118 ms
    webview fake microphone: False
    latency: setup 418
    latency: ready 576
    latency: start hotkey
    latency: shown 25
    latency: listening 107
    latency: listening 131
    latency: heard 1383
    latency: words 1384
    latency: recognized 1449
    latency: asked 1476
    latency: acted 1829
    latency: start hotkey
    latency: shown 18
    latency: listening 89
    latency: listening 143
    latency: heard 1327
    latency: words 1336
    latency: recognized 1419
    latency: asked 1445
    latency: acted 1452
    latency: start hotkey
    latency: shown 19
    latency: listening 49
    latency: listening 89
    latency: heard 1255
    latency: words 1257
    latency: recognized 1403
    latency: asked 1417
    latency: acted 1423
    latency: start hotkey
    test model::tests::a_stopped_request_is_not_sent_and_a_stop_while_connecting_keeps_the_words ... ok
    
    failures:
    
    ---- model::tests::the_lines_of_the_answer_are_given_as_they_come_and_a_redirect_is_not_followed stdout ----
    
    thread 'model::tests::the_lines_of_the_answer_are_given_as_they_come_and_a_redirect_is_not_followed' (2420) panicked at crates\beekeeper-platform\src\model.rs:178:9:
    assertion `left == right` failed
      left: Err(Network)
     right: Ok(200)
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        model::tests::the_lines_of_the_answer_are_given_as_they_come_and_a_redirect_is_not_followed
    
    test result: FAILED. 18 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s
    
    error: test failed, to rerun pass `-p beekeeper-platform --lib`
         Running tests\smart.rs (target\debug\build\beekeeper-core/2a75393be3b30450\out\smart-2a75393be3b30450.exe)
         Running tests\speech.rs (target\debug\build\beekeeper-core/88fc9ee8b53268cb\out\speech-88fc9ee8b53268cb.exe)
         Running tests\stitch.rs (target\debug\build\beekeeper-core/38eac80fc1e37370\out\stitch-38eac80fc1e37370.exe)
         Running tests\wake_listener.rs (target\debug\build\beekeeper-core/55b4143b2ad68e24\out\wake_listener-55b4143b2ad68e24.exe)
         Running tests\wake_phrase.rs (target\debug\build\beekeeper-core/

Unit tests: 0 of 36630 failed, 0 failing files or specs

End to end: 153 passed, 0 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## verify:windows failures

No check failed.
