# Windows test of hive-all d1bf7b3: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/53130177558

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3613 ms
-	971	231	300	300	171	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1363	137	137	100	123	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	637	205	205	100	145	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	944	-65	300	300	153	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	502	208	208	100	148	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1230	230	300	300	170	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1169	209	300	300	149	screenshot	Take a screenshot	D:\a\_temp\bench\said\16.wav
-	1016	196	196	80	156	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 153 and 171 ms
== woken
loaded in 3960 ms
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
wake: 79 ms of audio after the phrase, then 39 ms of work
118	-	-	-	-	427	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 47 ms of work
386	765	175	359	311	265	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 47 ms of work
386	720	190	191	111	270	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 51 ms of work
390	839	175	176	91	339	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 54 ms of work
393	811	113	114	91	266	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 191 and 359 ms; of it, silence waited for 111 and 311 ms; longest decode 270 and 339 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
cold start ms: setup 459, ready 638 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 32 | 35 | 33 | 31 | 32 | 100 |
| listening | 135 | 89 | 62 | 63 | 74 | 300 |
| silence waited | 294 | 217 | 165 | 190 | 176 | - |
| recognition | 23 | 107 | 129 | 129 | 125 | - |
| action | 54 | 14 | 7 | 7 | 5 | - |
| last word to action | 474 | 368 | 315 | 343 | 324 | 150 |
- Linux: present=yes pages=success contract=success clippy=failure test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=failure test=success build=success photo=success vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=failure test=failure build=success photo=success vosk=success sherpa=success bundle=success installed=failure latency=success listenbench=success
    installed: installer exit 0
    installed: installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
    installed: took over the old notes
    cold start ms: setup 459, ready 638 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 32 | 35 | 33 | 31 | 32 | 100 |
    | listening | 135 | 89 | 62 | 63 | 74 | 300 |
    | silence waited | 294 | 217 | 165 | 190 | 176 | - |
    | recognition | 23 | 107 | 129 | 129 | 125 | - |
    | action | 54 | 14 | 7 | 7 | 5 | - |
    | last word to action | 474 | 368 | 315 | 343 | 324 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3613 ms
    -	971	231	300	300	171	datetime	What time is it?
    -	1363	137	137	100	123	open-website	Open YouTube in Brave Browser
    -	637	205	205	100	145	open-app	Open Notepad
    -	944	-65	300	300	153	timer	set a timer for five minutes
    -	502	208	208	100	148	volume	turn up the volume
    -	1230	230	300	300	170	weather	What's the weather today?
    -	1169	209	300	300	149	screenshot	Take a screenshot
    -	1016	196	196	80	156	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 153 and 171 ms
    == woken
    loaded in 3960 ms
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    wake: 79 ms of audio after the phrase, then 39 ms of work
    118	-	-	-	-	427	-	
    wake: 339 ms of audio after the phrase, then 47 ms of work
    386	765	175	359	311	265	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 47 ms of work
    386	720	190	191	111	270	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 51 ms of work
    390	839	175	176	91	339	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 54 ms of work
    393	811	113	114	91	266	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 191 and 359 ms; of it, silence waited for 111 and 311 ms; longest decode 270 and 339 ms
    webview fake microphone: False
    latency: setup 459
    latency: ready 638
    latency: start hotkey
    latency: shown 32
    latency: listening 135
    latency: listening 173
    latency: heard 1501
    latency: words 1503
    latency: decoded 1512
    latency: ended-Soon-behind20 1515
    latency: recognized 1524
    latency: asked 1627
    latency: zone 1634
    latency: acted 1681
    latency: start hotkey
    latency: shown 35
    latency: listening 89
    latency: listening 160
    latency: heard 1378
    latency: words 1379
    latency: decoded 1478
    latency: ended-Soon-behind0 1483
    latency: recognized 1485
    latency: asked 1515
    latency: zone 1524
    latency: acted 1529
    latency: start hotkey
    latency: shown 33
    latency: listening 62
    latency: listening 131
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
