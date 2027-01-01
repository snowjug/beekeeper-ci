# Windows test of hive-all da999c9: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/53120597743

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3087 ms
-	918	178	300	300	118	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1330	113	113	100	90	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	610	-210	152	100	92	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	902	-91	300	300	102	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	474	172	172	100	112	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1187	187	300	300	127	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1117	157	300	300	97	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	955	135	135	80	95	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 102 and 127 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3420 ms
wake: 79 ms of audio after the phrase, then 23 ms of work
102	-	-	-	-	46	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 34 ms of work
373	925	176	311	311	105	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 37 ms of work
376	619	162	162	111	91	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 36 ms of work
375	919	150	150	91	99	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 34 ms of work
373	1369	112	112	91	109	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 162 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 105 and 109 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
cold start ms: setup 453, ready 595 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 32 | 25 | 25 | 28 | 30 | 100 |
| listening | 118 | 97 | 73 | 54 | 61 | 300 |
| silence waited | 341 | 321 | 114 | 186 | 154 | - |
| recognition | 1067 | 1075 | 151 | 145 | 156 | - |
| action | 43 | 8 | 5 | 9 | 34 | - |
| last word to action | 1514 | 1437 | 314 | 386 | 355 | 150 |
- Linux: present=yes pages=success contract=success clippy=failure test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
    error: very complex type used. Consider factoring parts into `type` definitions
        --> crates/beekeeper-core/src/audit.rs:2370:22
         |
    2370 |         let changes: [(Problem, fn(&mut Vec<String>)); 3] = [
         |                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
         |
         = help: for further information visit https://clippy.rust-lang.org/rust-1.101.0/index.html#type_complexity
         = note: `-D clippy::type-complexity` implied by `-D warnings`
         = help: to override `-D warnings` add `#[allow(clippy::type_complexity)]`
    --
    error: could not compile `beekeeper-core` (lib test) due to 1 previous error
    warning: build failed, waiting for other jobs to finish...
- macOS: present=yes pages=success contract=skipped clippy=failure test=success build=success photo=success vosk=success sherpa=success bundle=skipped installed=skipped latency=skipped listenbench=skipped
    error: very complex type used. Consider factoring parts into `type` definitions
        --> crates/beekeeper-core/src/audit.rs:2370:22
         |
    2370 |         let changes: [(Problem, fn(&mut Vec<String>)); 3] = [
         |                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
         |
         = help: for further information visit https://clippy.rust-lang.org/rust-1.101.0/index.html#type_complexity
         = note: `-D clippy::type-complexity` implied by `-D warnings`
         = help: to override `-D warnings` add `#[allow(clippy::type_complexity)]`
    --
    error: could not compile `beekeeper-core` (lib test) due to 1 previous error
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=failure test=failure build=success photo=success vosk=success sherpa=success bundle=success installed=failure latency=success listenbench=success
    installed: installer exit 0
    installed: installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
    installed: took over the old notes
    cold start ms: setup 453, ready 595 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 32 | 25 | 25 | 28 | 30 | 100 |
    | listening | 118 | 97 | 73 | 54 | 61 | 300 |
    | silence waited | 341 | 321 | 114 | 186 | 154 | - |
    | recognition | 1067 | 1075 | 151 | 145 | 156 | - |
    | action | 43 | 8 | 5 | 9 | 34 | - |
    | last word to action | 1514 | 1437 | 314 | 386 | 355 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3087 ms
    -	918	178	300	300	118	datetime	What time is it?
    -	1330	113	113	100	90	open-website	Open YouTube in Brave Browser
    -	610	-210	152	100	92	open-app	Open Notepad
    -	902	-91	300	300	102	timer	set a timer for five minutes
    -	474	172	172	100	112	volume	turn up the volume
    -	1187	187	300	300	127	weather	What's the weather today?
    -	1117	157	300	300	97	screenshot	take a screenshot
    -	955	135	135	80	95	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 102 and 127 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3420 ms
    wake: 79 ms of audio after the phrase, then 23 ms of work
    102	-	-	-	-	46	-	
    wake: 339 ms of audio after the phrase, then 34 ms of work
    373	925	176	311	311	105	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 37 ms of work
    376	619	162	162	111	91	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 36 ms of work
    375	919	150	150	91	99	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 34 ms of work
    373	1369	112	112	91	109	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 162 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 105 and 109 ms
    webview fake microphone: False
    latency: setup 453
    latency: ready 595
    latency: start hotkey
    latency: shown 32
    latency: listening 118
    latency: listening 182
    latency: heard 1531
    latency: words 1534
    latency: decoded 2594
    latency: ended-Soon-behind0 2597
    latency: recognized 2598
    latency: asked 2661
    latency: zone 2667
    latency: acted 2704
    latency: start hotkey
    latency: shown 25
    latency: listening 97
    latency: listening 148
    latency: heard 1490
    latency: words 1491
    latency: decoded 2562
    latency: ended-Soon-behind0 2565
    latency: recognized 2565
    latency: asked 2598
    latency: zone 2603
    latency: acted 2606
    latency: start hotkey
    latency: shown 25
    latency: listening 73
    latency: listening 92
    error: very complex type used. Consider factoring parts into `type` definitions
        --> crates\beekeeper-core\src\audit.rs:2370:22
         |
    2370 |         let changes: [(Problem, fn(&mut Vec<String>)); 3] = [
         |                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
         |
         = help: for further information visit https://clippy.rust-lang.org/rust-1.101.0/index.html#type_complexity
         = note: `-D clippy::type-complexity` implied by `-D warnings`
         = help: to override `-D warnings` add `#[allow(clippy::type_complexity)]`
    --
    error: could not compile `beekeeper-core` (lib test) due to 1 previous error
    warning: build failed, waiting for other jobs to finish...
    error: using `chunks_exact` with a constant chunk size
       --> crates\beekeeper-platform\src\health.rs

Unit tests: 0 of 36774 failed, 0 failing files or specs

End to end: 153 passed, 0 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## verify:windows failures

No check failed.
