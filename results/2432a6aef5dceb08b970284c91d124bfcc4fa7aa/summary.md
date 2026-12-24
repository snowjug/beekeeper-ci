# Windows test of hive-all d1fcfc9: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/51545756810

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 2974 ms
-	-	-	-	-	0	-		D:\a\_temp\bench\10.wav
-	-	-	-	-	0	-		D:\a\_temp\bench\11.wav
-	-	-	-	-	0	-		D:\a\_temp\bench\12.wav
-	-	-	-	-	0	-		D:\a\_temp\bench\13.wav
-	-	-	-	-	0	-		D:\a\_temp\bench\14.wav
-	-	-	-	-	0	-		D:\a\_temp\bench\15.wav
433	905	155	310	310	85	datetime	What time is it?	D:\a\_temp\bench\16.wav
431	590	150	310	310	80	open-app	Open notepad	D:\a\_temp\bench\17.wav
433	470	-	710	710	36	-	immute	D:\a\_temp\bench\18.wav
-	-	-	-	-	0	-		D:\a\_temp\bench\19.wav
2 commands, median and p90: last word to decision 310 and 310 ms; of it, silence waited for 310 and 310 ms; longest decode 85 and 85 ms
the wake word was missed 7 times
| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 18 | 16 | 17 | 18 | 17 | 100 |
| listening | - | - | - | - | - | 300 |
| silence waited | - | - | - | - | - | - |
| recognition | - | - | - | - | - | - |
| action | - | - | - | 47 | 82 | - |
| last word to action | - | - | - | - | - | 150 |
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped latency=skipped listenbench=skipped
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success sherpa=success bundle=success latency=success listenbench=failure
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 18 | 16 | 17 | 18 | 17 | 100 |
    | listening | - | - | - | - | - | 300 |
    | silence waited | - | - | - | - | - | - |
    | recognition | - | - | - | - | - | - |
    | action | - | - | - | 47 | 82 | - |
    | last word to action | - | - | - | - | - | 150 |
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 2974 ms
    -	-	-	-	-	0	-	
    -	-	-	-	-	0	-	
    -	-	-	-	-	0	-	
    -	-	-	-	-	0	-	
    -	-	-	-	-	0	-	
    -	-	-	-	-	0	-	
    433	905	155	310	310	85	datetime	What time is it?
    431	590	150	310	310	80	open-app	Open notepad
    433	470	-	710	710	36	-	immute
    -	-	-	-	-	0	-	
    2 commands, median and p90: last word to decision 310 and 310 ms; of it, silence waited for 310 and 310 ms; longest decode 85 and 85 ms
    the wake word was missed 7 times
    webview fake microphone: False
    latency: start hotkey
    latency: shown 18
    latency: start hotkey
    latency: shown 16
    latency: start hotkey
    latency: shown 17
    latency: start hotkey
    latency: shown 18
    latency: asked 3427
    latency: acted 3474
    latency: start hotkey
    latency: shown 17
    latency: asked 3050
    latency: acted 3132
    Not in the Rust app yet: voice:listen
    Not in the Rust app yet: voice:listen
    Not in the Rust app yet: voice:listen
    Not in the Rust app yet: voice:listen
    Not in the Rust app yet: voice:listen
    app: Not in the Rust app yet: voice:listen
    test model::tests::a_stopped_request_is_not_sent_and_a_stop_while_connecting_keeps_the_words ... ok
    
    failures:
    
    ---- model::tests::what_a_refusal_says_is_not_given stdout ----
    
    thread 'model::tests::what_a_refusal_says_is_not_given' (4400) panicked at crates\beekeeper-platform\src\model.rs:195:9:
    assertion `left == right` failed
      left: (Err(Network), 0)
     right: (Ok(500), 0)
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        model::tests::what_a_refusal_says_is_not_given
    
    test result: FAILED. 18 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s
    
    error: test failed, to rerun pass `-p beekeeper-platform --lib`
         Running tests\smart.rs (target\debug\build\beekeeper-core/6b72e5e5d1bb0266\out\smart-6b72e5e5d1bb0266.exe)
         Running tests\speech.rs (target\debug\build\beekeeper-core/860b8054e0d2e397\out\speech-860b8054e0d2e397.exe)
         Running tests\stitch.rs (target\debug\build\beekeeper-core/448d869e50851fe9\out\stitch-448d869e50851fe9.exe)
         Running tests\wake_listener.rs (target\debug\build\beekeeper-core/b3e23660f0820975\out\wake_listener-b3e23660f0820975.exe)
         Running tests\wake_phrase.rs (target\debug\build\beekeeper-core/1286755c57e15927\out\wake_phrase-1286755c57e15927.exe)
         Running unittests src\lib.rs (target\debug\build\beekeeper-platform/e564e60141664b6c\out\beekeeper_platform-e564e60141664b6c.exe)
        model::tests::what_a_refusal_says_is_not_given
    
    test result: FAILED. 18 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s
    
    error: test failed, to rerun pass `-p beekeeper-platform --lib`
    total 68656
    drwxr-xr-x 1 runneradmin 197121        0 Dec 14  2022 .
    drwxr-xr-x 1 runneradmin 197121        0 Dec 24 08:32 ..
    -rwxr-xr-x 1 runneradmin 197121   606425 Dec 14  2022 libgcc_s_seh-1.dll
    -rwxr-xr-x 1 runneradmin 197121 26619146 Dec 14  2022 libstdc++-6.dll
    -rwxr-xr-x 1 runneradmin 197121 26447872 Dec 14  2022 libvosk.dll
    -rw-r--r-- 1 runneradmin 197121 16230308 Dec 14  2022 libvosk.lib
    -rwxr-xr-x 1 runneradmin 197121   366907 Dec 14  2022 libwinpthread-1.dll
    -rw-r

Unit tests: 0 of 36607 failed, 0 failing files or specs

End to end: 152 passed, 0 failed, 1 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## e2e passed only on a retry (make these steady)
- scroll-capture.spec.ts: takes the whole of a text file in Notepad

## verify:windows failures

No check failed.
