# Windows test of hive-all d666cc4: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51462994423

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
- Linux: present=yes pages=success contract=failure clippy=success test=failure build=success photo=skipped vosk=success sherpa=success bundle=skipped
    test names_mean_the_programs_that_the_app_takes_them_for ... FAILED
    
    failures:
    
    ---- names_mean_the_programs_that_the_app_takes_them_for stdout ----
    
    thread 'names_mean_the_programs_that_the_app_takes_them_for' (5750) panicked at crates/beekeeper-core/tests/processes.rs:78:5:
    1 wrong:
    ["powershell",[115],null] / ["powershell",[],null]
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        names_mean_the_programs_that_the_app_takes_them_for
    
    test result: FAILED. 3 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
    
    error: test failed, to rerun pass `-p beekeeper-core --test processes`
    total 25404
    drwxr-xr-x 2 runner runner     4096 Dec 14  2022 .
    drwxr-xr-x 4 runner runner     4096 Dec 23 23:27 ..
    -rwxr-xr-x 1 runner runner 25986496 Dec 14  2022 libvosk.so
    -rw-r--r-- 1 runner runner    12445 Dec 14  2022 vosk_api.h
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped
- Windows: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=success

Unit tests: 0 of 36338 failed, 2 failing files or specs

End to end: 148 passed, 2 failed, 0 flaky, 2 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)

## tests/e2e/basics.spec.ts (e2e, 1 failing)
- "set volume to thirty" sets it: Error: The effect did not come. The bar showed: “said volume two thirty” Search “said volume two thirty”

## tests/e2e/basics.spec.ts (e2e, 1 failing)
- "set brightness to forty" sets it: Error: The effect did not come. The bar showed: “said brightness to forty” Search “said brightness to forty”

## verify:windows failures

No check failed.
