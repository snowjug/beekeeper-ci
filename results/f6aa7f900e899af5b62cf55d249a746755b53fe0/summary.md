# Windows test of hive-all 62e1718: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/53125385989

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3589 ms
-	960	220	300	300	160	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1363	134	134	100	123	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	628	209	209	100	149	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	944	-67	300	300	144	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	507	216	216	100	156	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1210	210	300	300	150	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1154	194	300	300	134	screenshot	Take a screenshot	D:\a\_temp\bench\said\16.wav
-	993	173	173	80	133	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 149 and 160 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 4715 ms
wake: 79 ms of audio after the phrase, then 39 ms of work
118	-	-	-	-	410	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 48 ms of work
387	760	175	354	311	260	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 47 ms of work
386	720	201	202	111	265	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 51 ms of work
390	828	163	163	91	320	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 50 ms of work
389	804	114	114	91	262	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 202 and 354 ms; of it, silence waited for 111 and 311 ms; longest decode 265 and 320 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
cold start ms: setup 455, ready 639 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 31 | 32 | 36 | 32 | 33 | 100 |
| listening | 128 | 79 | 67 | 60 | 60 | 300 |
| silence waited | 249 | 272 | 188 | 186 | 198 | - |
| recognition | 80 | 72 | 128 | 130 | 130 | - |
| action | 56 | 15 | 7 | 6 | 10 | - |
| last word to action | 418 | 389 | 336 | 336 | 355 | 150 |
- Linux: present=yes pages=success contract=success clippy=failure test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=failure test=success build=success photo=success vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=failure test=failure build=success photo=success vosk=success sherpa=success bundle=success installed=failure latency=success listenbench=success
    installed: installer exit 0
    installed: installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
    installed: took over the old notes
    cold start ms: setup 455, ready 639 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 31 | 32 | 36 | 32 | 33 | 100 |
    | listening | 128 | 79 | 67 | 60 | 60 | 300 |
    | silence waited | 249 | 272 | 188 | 186 | 198 | - |
    | recognition | 80 | 72 | 128 | 130 | 130 | - |
    | action | 56 | 15 | 7 | 6 | 10 | - |
    | last word to action | 418 | 389 | 336 | 336 | 355 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3589 ms
    -	960	220	300	300	160	datetime	What time is it?
    -	1363	134	134	100	123	open-website	Open YouTube in Brave Browser
    -	628	209	209	100	149	open-app	Open Notepad
    -	944	-67	300	300	144	timer	set a timer for five minutes
    -	507	216	216	100	156	volume	turn up the volume
    -	1210	210	300	300	150	weather	What's the weather today?
    -	1154	194	300	300	134	screenshot	Take a screenshot
    -	993	173	173	80	133	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 149 and 160 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 4715 ms
    wake: 79 ms of audio after the phrase, then 39 ms of work
    118	-	-	-	-	410	-	
    wake: 339 ms of audio after the phrase, then 48 ms of work
    387	760	175	354	311	260	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 47 ms of work
    386	720	201	202	111	265	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 51 ms of work
    390	828	163	163	91	320	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 50 ms of work
    389	804	114	114	91	262	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 202 and 354 ms; of it, silence waited for 111 and 311 ms; longest decode 265 and 320 ms
    webview fake microphone: False
    latency: setup 455
    latency: ready 639
    latency: start hotkey
    latency: shown 31
    latency: listening 128
    latency: listening 176
    latency: heard 1449
    latency: words 1451
    latency: decoded 1520
    latency: ended-Soon-behind0 1524
    latency: recognized 1529
    latency: asked 1562
    latency: zone 1571
    latency: acted 1618
    latency: start hotkey
    latency: shown 32
    latency: listening 79
    latency: listening 174
    latency: heard 1423
    latency: words 1427
    latency: decoded 1487
    latency: ended-Soon-behind0 1492
    latency: recognized 1495
    latency: asked 1525
    latency: zone 1533
    latency: acted 1540
    latency: start hotkey
    latency: shown 36
    latency: listening 67
    latency: listening 120
         Running tests\takeover.rs (target\debug\build\beekeeper-platform/801e3f40033b5c54\out\takeover-801e3f40033b5c54.exe)
         Running tests\windows_actions.rs (target\debug\build\beekeeper-platform/56f08af41c23360a\out\windows_actions-56f08af41c23360a.exe)
         Running tests\windows_keys.rs (target\debug\build\beekeeper-platform/7f879e7535dd8608\out\windows_keys-7f879e7535dd8608.exe)
         Running tests\windows_scroll.rs (target\debug\build\beekeeper-platform/9a3a72300cffdf62\out\windows_scroll-9a3a72300cffdf62.exe)
         Running tests\windows_typing.rs (target\debug\build\beekeeper-platform/dc39c2882edbfbc0\out\windows_typing-dc39c2882edbfbc0.exe)
    test types_what_was_said_into_the_window_with_the_keyboard has been running for over 60 seconds
    
         Running tests\windows_typing.rs (target\de

Unit tests: 0 of 36774 failed, 0 failing files or specs

End to end: 153 passed, 0 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## verify:windows failures

No check failed.
