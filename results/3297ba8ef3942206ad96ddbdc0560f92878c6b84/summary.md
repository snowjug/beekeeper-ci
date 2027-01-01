# Windows test of hive-all 5c19269: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/53142173914

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3351 ms
-	907	167	300	300	107	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1351	109	109	100	111	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	608	-212	158	100	98	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	905	-85	300	300	105	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	471	156	156	100	96	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1149	149	300	300	89	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1127	167	300	300	107	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	973	153	153	80	113	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 107 and 113 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3511 ms
wake: 79 ms of audio after the phrase, then 34 ms of work
113	-	-	-	-	332	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 41 ms of work
380	718	151	311	311	215	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 41 ms of work
380	681	153	154	111	221	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 43 ms of work
382	756	131	131	91	270	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 43 ms of work
382	754	93	93	91	219	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 154 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 221 and 270 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
cold start ms: setup 345, ready 476 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 23 | 18 | 18 | 17 | 19 | 100 |
| listening | 100 | 76 | 39 | 39 | 59 | 300 |
| silence waited | 165 | 146 | 142 | 168 | 145 | - |
| recognition | 104 | 114 | 155 | 151 | 154 | - |
| action | 36 | 9 | 4 | 4 | 4 | - |
| last word to action | 318 | 286 | 311 | 333 | 312 | 150 |
- Linux: present=yes pages=success contract=success clippy=failure test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=failure test=success build=success photo=success vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=failure test=failure build=success photo=success vosk=success sherpa=success bundle=success installed=failure latency=success listenbench=success
    installed: installer exit 0
    installed: installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
    installed: took over the old notes
    cold start ms: setup 345, ready 476 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 23 | 18 | 18 | 17 | 19 | 100 |
    | listening | 100 | 76 | 39 | 39 | 59 | 300 |
    | silence waited | 165 | 146 | 142 | 168 | 145 | - |
    | recognition | 104 | 114 | 155 | 151 | 154 | - |
    | action | 36 | 9 | 4 | 4 | 4 | - |
    | last word to action | 318 | 286 | 311 | 333 | 312 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3351 ms
    -	907	167	300	300	107	datetime	What time is it?
    -	1351	109	109	100	111	open-website	Open YouTube in Brave Browser
    -	608	-212	158	100	98	open-app	Open Notepad
    -	905	-85	300	300	105	timer	set a timer for five minutes
    -	471	156	156	100	96	volume	turn up the volume
    -	1149	149	300	300	89	weather	What's the weather today?
    -	1127	167	300	300	107	screenshot	take a screenshot
    -	973	153	153	80	113	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 107 and 113 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3511 ms
    wake: 79 ms of audio after the phrase, then 34 ms of work
    113	-	-	-	-	332	-	
    wake: 339 ms of audio after the phrase, then 41 ms of work
    380	718	151	311	311	215	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 41 ms of work
    380	681	153	154	111	221	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 43 ms of work
    382	756	131	131	91	270	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 43 ms of work
    382	754	93	93	91	219	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 154 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 221 and 270 ms
    webview fake microphone: False
    latency: setup 345
    latency: ready 476
    latency: start hotkey
    latency: shown 23
    latency: listening 100
    latency: listening 132
    latency: heard 1337
    latency: words 1351
    latency: decoded 1438
    latency: ended-Soon-behind0 1440
    latency: recognized 1441
    latency: asked 1454
    latency: zone 1460
    latency: acted 1490
    latency: start hotkey
    latency: shown 18
    latency: listening 76
    latency: listening 79
    latency: heard 1294
    latency: words 1295
    latency: decoded 1405
    latency: ended-Soon-behind0 1407
    latency: recognized 1408
    latency: asked 1425
    latency: zone 1431
    latency: acted 1434
    latency: start hotkey
    latency: shown 18
    latency: listening 39
    latency: listening 75
         Running tests\takeover.rs (target\debug\build\beekeeper-platform/801e3f40033b5c54\out\takeover-801e3f40033b5c54.exe)
         Running tests\windows_actions.rs (target\debug\build\beekeeper-platform/56f08af41c23360a\out\windows_actions-56f08af41c23360a.exe)
         Running tests\windows_keys.rs (target\debug\build\beekeeper-platform/7f879e7535dd8608\out\windows_keys-7f879e7535dd8608.exe)
         Running tests\windows_scroll.rs (target\debug\build\beekeeper-platform/9a3a72300cffdf62\out\windows_scroll-9a3a72300cffdf62.exe)
         Running tests\windows_typing.rs (target\debug\build\beekeeper-platform/dc39c2882edbfbc0\out\windows_typing-dc39c2882edbfbc0.exe)
    test types_what_was_said_into_the_window_with_the_keyboard has been running for over 60 seconds
    
         Running tests\windows_typing.rs (target\debug\bu

Unit tests: 0 of 36774 failed, 0 failing files or specs

End to end: 153 passed, 0 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## verify:windows failures

No check failed.
