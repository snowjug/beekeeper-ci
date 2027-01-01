# Windows test of hive-all 1438aba: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/53137169434

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 2609 ms
-	894	154	300	300	94	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1320	102	102	100	80	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	602	-218	140	100	80	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	873	-99	300	300	76	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	455	141	141	100	81	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1144	144	300	300	84	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1096	136	300	300	76	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	930	110	110	80	70	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 80 and 94 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 2929 ms
wake: 79 ms of audio after the phrase, then 32 ms of work
111	-	-	-	-	305	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 36 ms of work
375	708	131	311	311	185	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 46 ms of work
385	626	165	166	111	196	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 39 ms of work
378	721	118	118	91	237	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 37 ms of work
376	744	81	91	91	191	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 166 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 196 and 237 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
cold start ms: setup 293, ready 406 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 20 | 16 | 14 | 17 | 15 | 100 |
| listening | 90 | 42 | 36 | 36 | 34 | 300 |
| silence waited | 106 | 159 | 141 | 130 | 126 | - |
| recognition | 165 | 171 | 174 | 178 | 178 | - |
| action | 27 | 8 | 3 | 3 | 3 | - |
| last word to action | 313 | 360 | 327 | 320 | 319 | 150 |
- Linux: present=yes pages=success contract=success clippy=failure test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=failure test=success build=success photo=success vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=failure test=failure build=success photo=success vosk=success sherpa=success bundle=success installed=failure latency=success listenbench=success
    installed: installer exit 0
    installed: installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
    installed: took over the old notes
    cold start ms: setup 293, ready 406 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 20 | 16 | 14 | 17 | 15 | 100 |
    | listening | 90 | 42 | 36 | 36 | 34 | 300 |
    | silence waited | 106 | 159 | 141 | 130 | 126 | - |
    | recognition | 165 | 171 | 174 | 178 | 178 | - |
    | action | 27 | 8 | 3 | 3 | 3 | - |
    | last word to action | 313 | 360 | 327 | 320 | 319 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 2609 ms
    -	894	154	300	300	94	datetime	What time is it?
    -	1320	102	102	100	80	open-website	Open YouTube in Brave Browser
    -	602	-218	140	100	80	open-app	Open Notepad
    -	873	-99	300	300	76	timer	set a timer for five minutes
    -	455	141	141	100	81	volume	turn up the volume
    -	1144	144	300	300	84	weather	What's the weather today?
    -	1096	136	300	300	76	screenshot	take a screenshot
    -	930	110	110	80	70	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 80 and 94 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 2929 ms
    wake: 79 ms of audio after the phrase, then 32 ms of work
    111	-	-	-	-	305	-	
    wake: 339 ms of audio after the phrase, then 36 ms of work
    375	708	131	311	311	185	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 46 ms of work
    385	626	165	166	111	196	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 39 ms of work
    378	721	118	118	91	237	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 37 ms of work
    376	744	81	91	91	191	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 166 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 196 and 237 ms
    webview fake microphone: False
    latency: setup 293
    latency: ready 406
    latency: start hotkey
    latency: shown 20
    latency: listening 90
    latency: listening 119
    latency: heard 1268
    latency: words 1269
    latency: decoded 1431
    latency: ended-Soon-behind0 1433
    latency: recognized 1433
    latency: asked 1448
    latency: zone 1453
    latency: acted 1475
    latency: start hotkey
    latency: shown 16
    latency: listening 42
    latency: listening 101
    latency: heard 1273
    latency: words 1274
    latency: decoded 1440
    latency: ended-Soon-behind0 1443
    latency: recognized 1444
    latency: asked 1466
    latency: zone 1471
    latency: acted 1474
    latency: start hotkey
    latency: shown 14
    latency: listening 36
    latency: listening 81
         Running tests\takeover.rs (target\debug\build\beekeeper-platform/801e3f40033b5c54\out\takeover-801e3f40033b5c54.exe)
         Running tests\windows_actions.rs (target\debug\build\beekeeper-platform/56f08af41c23360a\out\windows_actions-56f08af41c23360a.exe)
         Running tests\windows_keys.rs (target\debug\build\beekeeper-platform/7f879e7535dd8608\out\windows_keys-7f879e7535dd8608.exe)
         Running tests\windows_scroll.rs (target\debug\build\beekeeper-platform/9a3a72300cffdf62\out\windows_scroll-9a3a72300cffdf62.exe)
         Running tests\windows_typing.rs (target\debug\build\beekeeper-platform/dc39c2882edbfbc0\out\windows_typing-dc39c2882edbfbc0.exe)
    test types_what_was_said_into_the_window_with_the_keyboard has been running for over 60 seconds
    
         Running tests\windows_typing.rs (target\debug\build\beek

Unit tests: 0 of 36774 failed, 0 failing files or specs

End to end: 153 passed, 0 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## verify:windows failures

No check failed.
