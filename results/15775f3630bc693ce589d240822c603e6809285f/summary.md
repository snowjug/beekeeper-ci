# Windows test of hive-all 749b59b: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/53153588690

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3032 ms
-	918	178	300	300	118	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1333	114	114	100	93	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	618	-202	162	100	102	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	929	-83	300	300	130	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	496	174	174	100	114	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1169	169	300	300	109	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1132	172	300	300	112	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	965	145	145	80	105	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 112 and 130 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3313 ms
wake: 79 ms of audio after the phrase, then 34 ms of work
113	-	-	-	-	320	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 41 ms of work
380	719	152	311	311	218	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 43 ms of work
382	661	152	152	111	221	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 43 ms of work
382	757	132	132	91	269	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 41 ms of work
380	755	101	101	91	216	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 152 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 221 and 269 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
starts at sign-in
uninstalled
cold start ms: setup 1187, ready 1330 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 14 | 15 | 15 | 13 | 15 | 100 |
| listening | 104 | 38 | 34 | 33 | 36 | 300 |
| silence waited | 203 | 248 | 159 | 163 | 180 | - |
| recognition | 83 | 114 | 155 | 153 | 125 | - |
| action | 47 | 11 | 6 | 8 | 9 | - |
| last word to action | 366 | 395 | 334 | 333 | 324 | 150 |
over the limit: ready 1330 > 1000
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
    app: Not in the Rust app yet: notch:voice
    app: Not in the Rust app yet: notch:voice
notch seen G1 G2: an input window and a glass window: layered, click-through, topmost, tool, never active
notch seen G3: the pill is centred at the top edge of the screen
notch seen G8: it did not take the focus
notch seen G8: Alt+F4 (WM_CLOSE) does not close it
notch seen G58: the glass is left out of screen captures
notch seen G160: the pointer resting on the pill opens it (after 2050 ms)
notch seen G165: leaving closes it
notch seen G162: in open-by-click mode hovering does not open it
notch seen G162: in open-by-click mode a click opens it
notch seen G166: kept open, it stays open with the pointer away
notch seen G166: its pin button unpins and tells the app
notch seen G165: unpinned, it closes
notch seen G171: the wheel over the pill turns the volume up
notch seen G8: typing a time starts that timer
notch seen G8: after typing the keyboard goes back
notch FAILED G167: reopened, it is back on Home
notch seen G169: a drop-down under the pointer stays past its time
notch seen G162: resting on it does not open the panel
notch seen G97: a click on it tells the app
notch FAILED G100: a working agent has its bubble
notch seen G10 G11: at 150% panel size a click lands on its button
notch seen G98 G99: a waiting agent's card drops down with its buttons
notch seen G98: Allow on the card answers that agent's question
notch unseen G17 G18: no window could be brought to the front here
notch seen G114: a request opens the panel at its page, over the desktop
notch seen G1: quit closes the windows
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success sherpa=success bundle=success installed=success latency=failure listenbench=success
    installed: installer exit 0
    installed: installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
    installed: took over the old notes
    installed: starts at sign-in
    installed: uninstalled
    cold start ms: setup 1187, ready 1330 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 14 | 15 | 15 | 13 | 15 | 100 |
    | listening | 104 | 38 | 34 | 33 | 36 | 300 |
    | silence waited | 203 | 248 | 159 | 163 | 180 | - |
    | recognition | 83 | 114 | 155 | 153 | 125 | - |
    | action | 47 | 11 | 6 | 8 | 9 | - |
    | last word to action | 366 | 395 | 334 | 333 | 324 | 150 |
    over the limit: ready 1330 > 1000
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3032 ms
    -	918	178	300	300	118	datetime	What time is it?
    -	1333	114	114	100	93	open-website	Open YouTube in Brave Browser
    -	618	-202	162	100	102	open-app	Open Notepad
    -	929	-83	300	300	130	timer	set a timer for five minutes
    -	496	174	174	100	114	volume	turn up the volume
    -	1169	169	300	300	109	weather	What's the weather today?
    -	1132	172	300	300	112	screenshot	take a screenshot
    -	965	145	145	80	105	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 112 and 130 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3313 ms
    wake: 79 ms of audio after the phrase, then 34 ms of work
    113	-	-	-	-	320	-	
    wake: 339 ms of audio after the phrase, then 41 ms of work
    380	719	152	311	311	218	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 43 ms of work
    382	661	152	152	111	221	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 43 ms of work
    382	757	132	132	91	269	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 41 ms of work
    380	755	101	101	91	216	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 152 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 221 and 269 ms
    webview fake microphone: False
    latency: setup 1187
    latency: ready 1330
    latency: start hotkey
    latency: shown 14
    latency: listening 104
    latency: listening 141
    latency: heard 1379
    latency: words 1381
    latency: decoded 1456
    latency: ended-Soon-behind0-reread0-gap179-read163 1461
    latency: recognized 1462
    latency: asked 1495
    latency: zone 1501
    latency: acted 1542
    latency: start hotkey
    latency: shown 15
    latency: listening 38
    latency: listening 117
    latency: heard 1358
    latency: words 1359
    latency: decoded 1468
    latency: ended-Soon-behind0-reread0-gap142-read140 1471
    latency: recognized 1472
    latency: asked 1494
    latency: zone 1502
    latency: acted 1505
    latency: start hotkey
    latency: shown 15
    latency: listening 34
    latency: listening 80
    Not in the Rust app yet: notch:voice
    Not in the Rust app yet: notch:voice
    Not in the Rust app yet: notch:voice
    Not in the Rust app yet: notch:voice
    Not in the Rust app yet: notch:voice
    Not in the Rust app yet: notch:voice
    Not in the Rust app yet: notch:voice
    Not in the Rust app yet: notch:voice
    Not in the Rust app yet: notch:voice
    Not in the Rust app yet: notch:voice
    Not in the Rust app yet: notch:voice
    Not in the Rust app yet: notch:voice
    app: Not in the Rust app yet: notch:voice
    app: Not in the Rust app yet: notch:voice
    app: Not in the Rust app yet: notch:voice
    app: Not in the Rust app yet: notch:voice
    test 

Unit tests: 0 of 36783 failed, 0 failing files or specs

End to end: 153 passed, 0 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## verify:windows failures

No check failed.
