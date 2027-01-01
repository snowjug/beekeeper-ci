# Windows test of hive-all df7c39f: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/53146711059

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 2329 ms
-	897	157	300	300	97	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1302	101	101	100	62	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	596	-224	130	100	70	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	869	-101	300	300	70	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	458	127	127	100	67	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1130	130	300	300	70	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1090	130	300	300	70	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	930	110	110	80	70	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 70 and 97 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 2526 ms
wake: 79 ms of audio after the phrase, then 29 ms of work
108	-	-	-	-	259	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 36 ms of work
375	702	127	311	311	175	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 37 ms of work
376	609	126	126	111	181	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 38 ms of work
377	708	108	108	91	220	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 38 ms of work
377	733	79	91	91	179	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 126 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 181 and 220 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
starts at sign-in
uninstalled
cold start ms: setup 303, ready 398 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 18 | 12 | 11 | 10 | 11 | 100 |
| listening | 86 | 41 | 29 | 27 | 54 | 300 |
| silence waited | 105 | 181 | 126 | 120 | 114 | - |
| recognition | 165 | 159 | 177 | 184 | 178 | - |
| action | 25 | 9 | 3 | 3 | 3 | - |
| last word to action | 309 | 364 | 314 | 319 | 306 | 150 |
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=success installed=success latency=success listenbench=success
    installed: installer exit 0
    installed: installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
    installed: took over the old notes
    installed: starts at sign-in
    installed: uninstalled
    cold start ms: setup 303, ready 398 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 18 | 12 | 11 | 10 | 11 | 100 |
    | listening | 86 | 41 | 29 | 27 | 54 | 300 |
    | silence waited | 105 | 181 | 126 | 120 | 114 | - |
    | recognition | 165 | 159 | 177 | 184 | 178 | - |
    | action | 25 | 9 | 3 | 3 | 3 | - |
    | last word to action | 309 | 364 | 314 | 319 | 306 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 2329 ms
    -	897	157	300	300	97	datetime	What time is it?
    -	1302	101	101	100	62	open-website	Open YouTube in Brave Browser
    -	596	-224	130	100	70	open-app	Open Notepad
    -	869	-101	300	300	70	timer	set a timer for five minutes
    -	458	127	127	100	67	volume	turn up the volume
    -	1130	130	300	300	70	weather	What's the weather today?
    -	1090	130	300	300	70	screenshot	take a screenshot
    -	930	110	110	80	70	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 70 and 97 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 2526 ms
    wake: 79 ms of audio after the phrase, then 29 ms of work
    108	-	-	-	-	259	-	
    wake: 339 ms of audio after the phrase, then 36 ms of work
    375	702	127	311	311	175	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 37 ms of work
    376	609	126	126	111	181	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 38 ms of work
    377	708	108	108	91	220	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 38 ms of work
    377	733	79	91	91	179	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 126 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 181 and 220 ms
    webview fake microphone: False
    latency: setup 303
    latency: ready 398
    latency: start hotkey
    latency: shown 18
    latency: listening 86
    latency: listening 110
    latency: heard 1263
    latency: words 1265
    latency: decoded 1426
    latency: ended-Soon-behind0-reread0-gap79-read77 1428
    latency: recognized 1428
    latency: asked 1442
    latency: zone 1446
    latency: acted 1467
    latency: start hotkey
    latency: shown 12
    latency: listening 41
    latency: listening 110
    latency: heard 1294
    latency: words 1295
    latency: decoded 1450
    latency: ended-Soon-behind0-reread0-gap85-read83 1452
    latency: recognized 1453
    latency: asked 1468
    latency: zone 1475
    latency: acted 1477
    latency: start hotkey
    latency: shown 11
    latency: listening 29
    latency: listening 63

Unit tests: 0 of 36778 failed, 0 failing files or specs

End to end: 153 passed, 0 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## verify:windows failures

No check failed.
