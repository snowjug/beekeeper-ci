# Windows test of hive-all da4fcb3: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/53115832101

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3814 ms
-	948	208	300	300	148	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1359	129	129	100	119	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	637	207	207	100	147	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	970	-57	300	300	170	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	495	212	212	100	152	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1205	205	300	300	145	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1169	209	300	300	149	screenshot	Take a screenshot	D:\a\_temp\bench\said\16.wav
-	1030	210	210	80	170	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 149 and 170 ms
== woken
loaded in 4305 ms
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
wake: 79 ms of audio after the phrase, then 40 ms of work
119	-	-	-	-	65	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 54 ms of work
393	971	222	311	311	151	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 63 ms of work
402	632	222	222	111	151	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 56 ms of work
395	963	194	194	91	143	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 60 ms of work
399	1393	137	137	91	133	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 222 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 151 and 151 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
cold start ms: setup 470, ready 649 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 36 | 34 | 34 | 37 | 31 | 100 |
| listening | 140 | 109 | 65 | 64 | 61 | 300 |
| silence waited | 254 | 276 | 181 | 200 | 201 | - |
| recognition | 80 | 73 | 134 | 130 | 133 | - |
| action | 60 | 13 | 8 | 7 | 6 | - |
| last word to action | 435 | 388 | 336 | 349 | 365 | 150 |
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success sherpa=success bundle=success installed=failure latency=success listenbench=success
    installed: installer exit 0
    installed: installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
    installed: took over the old notes
    cold start ms: setup 470, ready 649 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 36 | 34 | 34 | 37 | 31 | 100 |
    | listening | 140 | 109 | 65 | 64 | 61 | 300 |
    | silence waited | 254 | 276 | 181 | 200 | 201 | - |
    | recognition | 80 | 73 | 134 | 130 | 133 | - |
    | action | 60 | 13 | 8 | 7 | 6 | - |
    | last word to action | 435 | 388 | 336 | 349 | 365 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3814 ms
    -	948	208	300	300	148	datetime	What time is it?
    -	1359	129	129	100	119	open-website	Open YouTube in Brave Browser
    -	637	207	207	100	147	open-app	Open Notepad
    -	970	-57	300	300	170	timer	set a timer for five minutes
    -	495	212	212	100	152	volume	turn up the volume
    -	1205	205	300	300	145	weather	What's the weather today?
    -	1169	209	300	300	149	screenshot	Take a screenshot
    -	1030	210	210	80	170	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 149 and 170 ms
    == woken
    loaded in 4305 ms
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    wake: 79 ms of audio after the phrase, then 40 ms of work
    119	-	-	-	-	65	-	
    wake: 339 ms of audio after the phrase, then 54 ms of work
    393	971	222	311	311	151	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 63 ms of work
    402	632	222	222	111	151	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 56 ms of work
    395	963	194	194	91	143	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 60 ms of work
    399	1393	137	137	91	133	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 222 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 151 and 151 ms
    webview fake microphone: False
    latency: setup 470
    latency: ready 649
    latency: start hotkey
    latency: shown 36
    latency: listening 140
    latency: listening 190
    latency: heard 1466
    latency: words 1468
    latency: decoded 1540
    latency: ended-Soon-behind0 1544
    latency: recognized 1546
    latency: asked 1587
    latency: zone 1594
    latency: acted 1647
    latency: start hotkey
    latency: shown 34
    latency: listening 109
    latency: listening 182
    latency: heard 1457
    latency: words 1466
    latency: decoded 1522
    latency: ended-Soon-behind0 1528
    latency: recognized 1530
    latency: asked 1556
    latency: zone 1560
    latency: acted 1569
    latency: start hotkey
    latency: shown 34
    latency: listening 65
    latency: listening 129
         Running tests\takeover.rs (target\debug\build\beekeeper-platform/801e3f40033b5c54\out\takeover-801e3f40033b5c54.exe)
         Running tests\windows_actions.rs (target\debug\build\beekeeper-platform/56f08af41c23360a\out\windows_actions-56f08af41c23360a.exe)
         Running tests\windows_keys.rs (target\debug\build\beekeeper-platform/7f879e7535dd8608\out\windows_keys-7f879e7535dd8608.exe)
         Running tests\windows_scroll.rs (target\debug\build\beekeeper-platform/9a3a72300cffdf62\out\windows_scroll-9a3a72300cffdf62.exe)
         Running tests\windows_typing.rs (target\debug\build\beekeeper-platform/dc39c2882edbfbc0\out\windows_typing-dc39c2882edbfbc0.exe)
    test types_what_was_said_into_the_window_with_the_keyboard has been running for over 60 seconds
    
         Running tests\windows_typing.rs (target\

Unit tests: 0 of 36774 failed, 0 failing files or specs

End to end: 153 passed, 0 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## verify:windows failures

No check failed.
