# Windows test of hive-all 35321fd: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/53161848458

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3073 ms
-	917	177	300	300	117	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1339	112	112	100	99	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	610	-210	165	100	105	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	900	-86	300	300	105	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	481	170	170	100	110	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1162	162	300	300	102	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1122	162	300	300	102	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	959	139	139	80	99	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 105 and 117 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3401 ms
wake: 79 ms of audio after the phrase, then 34 ms of work
113	-	-	-	-	333	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 43 ms of work
382	718	152	311	311	216	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 44 ms of work
383	678	153	153	111	238	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 44 ms of work
383	804	134	134	91	298	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 50 ms of work
389	756	92	92	91	238	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 153 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 238 and 298 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
starts at sign-in
uninstalled
cold start ms: setup 960, ready 1092 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 29 | 18 | 18 | 15 | 18 | 100 |
| listening | 127 | 62 | 38 | 34 | 48 | 300 |
| silence waited | 218 | 167 | 185 | 195 | 215 | - |
| recognition | 92 | 106 | 135 | 121 | 92 | - |
| action | 41 | 14 | 5 | 4 | 5 | - |
| last word to action | 380 | 305 | 342 | 331 | 329 | 150 |
over the limit: ready 1092 > 1000
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped notch=skipped installed=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped notch=skipped installed=skipped latency=skipped listenbench=skipped
notch idle: 46.875ms of processor time in 4 s (debug)
Compiling windows-numerics v0.3.1
   Compiling bitflags v2.13.2
   Compiling beekeeper-core v0.1.0 (D:\a\beekeeper-ci\beekeeper-ci\native\crates\beekeeper-core)
   Compiling windows v0.62.2
   Compiling png v0.18.1
   Compiling beekeeper-notch v0.1.0 (D:\a\beekeeper-ci\beekeeper-ci\native\crates\beekeeper-notch)
    Finished `release` profile [optimized] target(s) in 57.11s
     Running unittests src\lib.rs (target\release\build\beekeeper-notch/ae16aa7344ad4142\out\beekeeper_notch-ae16aa7344ad4142.exe)

running 1 test
test window::scrivania::on_a_real_desktop_the_notch_behaves has been running for over 60 seconds
notch seen G1 G2: an input window and a glass window: layered, click-through, topmost, tool, never active
notch seen G3: the pill is centred at the top edge of the screen
notch seen G8: it did not take the focus
notch seen G8: Alt+F4 (WM_CLOSE) does not close it
notch seen G58: the glass is left out of screen captures
notch seen G160: the first time, the pointer on the pill is seen after 0 ms, the panel is told to open after 222 ms, its first frame is on screen after 264 ms (at most 450) and it has grown after 448 ms; 13 frames of 16.5 ms, 41 ms at most (release)
notch seen G165: leaving closes it
notch seen G160: again, the pointer on the pill is seen after 0 ms, the panel is told to open after 254 ms, its first frame is on screen after 264 ms (at most 450) and it has grown after 462 ms; 22 frames of 15.2 ms, 62 ms at most (release)
notch seen G165: leaving closes it
notch seen G164 G47: a click on the closed pill opens it at once, with a ripple, and does nothing else
notch seen G162: in open-by-click mode hovering does not open it
notch seen G162: in open-by-click mode a click opens it
notch seen G166: kept open, it stays open with the pointer away
notch seen G166: its pin button unpins and tells the app
notch seen G170: a button acts as the mouse goes down
notch seen G165: unpinned, it closes
notch seen G166: the panel's shortcut opens it, and closes it
notch seen G166: closing it by the shortcut also unpins it
notch seen G171: the wheel over the pill turns the volume up
notch FAILED G123: the Controls page has its sliders
notch seen G155: with animations off the panel is at its full size at once, and a press makes no ripple
notch seen G8: typing a time starts that timer
notch seen G8: after typing the keyboard goes back
notch seen G171: the wheel on the Timer page steps the minutes by one
notch seen G167: reopened, it is back on Home
notch FAILED G96: an alert drops down
notch FAILED G156: a drop-down leaves after its time (2 s, gone after 0 ms)
notch FAILED G157: an alert drops down
notch FAILED G100: a working agent has its bubble
notch FAILED G161: on the side of the pill by a bubble it opens after Some(229) ms
notch seen G171: the wheel scrolls notifications by 48 DIP, the shelf and the clipboard by one tile
notch seen G170: a notification card acts when let go
notch seen G10 G11 G16: at 150% panel size, drawn anew, a click lands on its button
notch FAILED G98 G99: a waiting agent's card drops down with its buttons
notch unseen G17 G18: no window could be brought to the front here
notch unseen G17: no maximized window could be made here
notch seen G57 G59: the glass shows what is behind it, live (red behind: Some([138, 41, 44]), green: Some([38, 126, 41]))
notch seen G40 G68: with live glass off it is flat whatever is behind (Some([62, 52, 67]))
notch seen G24: a right click opens its menu, and Esc closes it
notch seen G14: after a display change it still opens, and is still left out of captures
notch seen G186: closed with nothing moving, it draws no frames
notch seen G114: a request opens the panel at its page, over the desktop
notch seen G1: quit closes the windows

thread 'window::scrivania::on_a_real_desktop_the_notch_behaves' (2996) panicked at crates\beekeeper-notch\src\scrivania.rs:542:5:

notch seen G1 G2: an input window and a glass window: layered, click-through, topmost, tool, never active
notch se
notch seen G1 G2: an input window and a glass window: layered, click-through, topmost, tool, never active
notch seen G3: the pill is centred at the top edge of the screen
notch seen G8: it did not take the focus
notch seen G8: Alt+F4 (WM_CLOSE) does not close it
notch seen G58: the glass is left out of screen captures
notch seen G160: the first time, the pointer on the pill is seen after 0 ms, the panel is told to open after 267 ms, its first frame is on screen after 298 ms (at most 900) and it has grown after 660 ms; 12 frames of 58.9 ms, 119 ms at most (debug)
notch seen G165: leaving closes it
notch seen G160: again, the pointer on the pill is seen after 1 ms, the panel is told to open after 311 ms, its first frame is on screen after 326 ms (at most 900) and it has grown after 664 ms; 15 frames of 46.1 ms, 109 ms at most (debug)
notch seen G165: leaving closes it
notch seen G164 G47: a click on the closed pill opens it at once, with a ripple, and does nothing else
notch seen G162: in open-by-click mode hovering does not open it
notch seen G162: in open-by-click mode a click opens it
notch seen G166: kept open, it stays open with the pointer away
notch seen G166: its pin button unpins and tells the app
notch seen G170: a button acts as the mouse goes down
notch seen G165: unpinned, it closes
notch seen G166: the panel's shortcut opens it, and closes it
notch seen G166: closing it by the shortcut also unpins it
notch seen G171: the wheel over the pill turns the volume up
notch FAILED G123: the Controls page has its sliders
notch seen G155: with animations off the panel is at its full size at once, and a press makes no ripple
notch seen G8: typing a time starts that timer
notch seen G8: after typing the keyboard goes back
notch seen G171: the wheel on the Timer page steps the minutes by one
notch seen G167: reopened, it is back on Home
notch FAILED G96: an alert drops down
notch FAILED G156: a drop-down leaves after its time (2 s, gone after 0 ms)
notch FAILED G157: an alert drops down
notch FAILED G100: a working agent has its bubble
notch FAILED G161: on the side of the pill by a bubble it opens after Some(227) ms
notch seen G171: the wheel scrolls notifications by 48 DIP, the shelf and the clipboard by one tile
notch seen G170: a notification card acts when let go
notch seen G10 G11 G16: at 150% panel size, drawn anew, a click lands on its button
notch FAILED G98 G99: a waiting agent's card drops down with its buttons
notch unseen G17 G18: no window could be brought to the front here
notch unseen G17: no maximized window could be made here
notch seen G57 G59: the glass shows what is behind it, live (red behind: Some([137, 40, 43]), green: Some([36, 125, 39]))
notch seen G40 G68: with live glass off it is flat whatever is behind (Some([60, 51, 66]))
notch seen G24: a right click opens its menu, and Esc closes it
notch seen G14: after a display change it still opens, and is still left out of captures
notch seen G186: closed with nothing moving, it draws no frames
notch seen G114: a request opens the panel at its page, over the desktop
notch seen G1: quit closes the windows
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success sherpa=success bundle=success notch=failure installed=success latency=failure listenbench=success
    notch rows seen: G1 G2 G3 G8 G10 G11 G14 G16 G24 G40 G47 G57 G58 G59 G68 G114 G155 G160 G162 G164 G165 G166 G167 G170 G171 G186 
    notch FAILED G123: the Controls page has its sliders
    notch FAILED G96: an alert drops down
    notch FAILED G156: a drop-down leaves after its time (2 s, gone after 0 ms)
    notch FAILED G157: an alert drops down
    notch FAILED G100: a working agent has its bubble
    notch FAILED G161: on the side of the pill by a bubble it opens after Some(227) ms
    notch FAILED G98 G99: a waiting agent's card drops down with its buttons
    notch FAILED G123: the Controls page has its sliders
    release: notch FAILED G156: a drop-down leaves after its time (2 s, gone after 0 ms)
    release: notch FAILED G161: on the side of the pill by a bubble it opens after Some(229) ms
    release: thread 'window::scrivania::on_a_real_desktop_the_notch_behaves' (2996) panicked at crates\beekeeper-notch\src\scrivania.rs:542:5:
    release: notch FAILED G156: a drop-down leaves after its time (2 s, gone after 0 ms)
    release: notch FAILED G161: on the side of the pill by a bubble it opens after Some(229) ms
    release: test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 74 filtered out; finished in 94.72s
    installed: installer exit 0
    installed: installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
    installed: took over the old notes
    installed: starts at sign-in
    installed: uninstalled
    cold start ms: setup 960, ready 1092 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 29 | 18 | 18 | 15 | 18 | 100 |
    | listening | 127 | 62 | 38 | 34 | 48 | 300 |
    | silence waited | 218 | 167 | 185 | 195 | 215 | - |
    | recognition | 92 | 106 | 135 | 121 | 92 | - |
    | action | 41 | 14 | 5 | 4 | 5 | - |
    | last word to action | 380 | 305 | 342 | 331 | 329 | 150 |
    over the limit: ready 1092 > 1000
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3073 ms
    -	917	177	300	300	117	datetime	What time is it?
    -	1339	112	112	100	99	open-website	Open YouTube in Brave Browser
    -	610	-210	165	100	105	open-app	Open Notepad
    -	900	-86	300	300	105	timer	set a timer for five minutes
    -	481	170	170	100	110	volume	turn up the volume
    -	1162	162	300	300	102	weather	What's the weather today?
    -	1122	162	300	300	102	screenshot	take a screenshot
    -	959	139	139	80	99	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 105 and 117 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3401 ms
    wake: 79 ms of audio after the phrase, then 34 ms of work
    113	-	-	-	-	333	-	
    wake: 339 ms of audio after the phrase, then 43 ms of work
    382	718	152	311	311	216	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 44 ms of work
    383	678	153	153	111	238	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 44 ms of work
    383	804	134	134	91	298	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 50 ms of work
    389	756	92	92	91	238	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 153 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 238 and 298 ms
    webview fake microphone: False
    latency: setup 960
    latency: ready 1092
    latency: start hotkey
    latency: shown 29
    latency: listening 127
    latency: listening 149
    latency: heard 1417
    latency: words 1419
    latency: decoded 1505
    latency: end

Unit tests: 0 of 36783 failed, 0 failing files or specs

End to end: 152 passed, 0 failed, 1 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## e2e passed only on a retry (make these steady)
- voice.spec.ts: what only sounds like "Hey Beekeeper" does not wake the assistant, and the phrase after it does

## verify:windows failures

No check failed.
