# Windows test of hive-all c50c5d7: PASS

https://github.com/snowjug/beekeeper-ci/actions/runs/51500325916

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: success

## native (Rust app)
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped latency=skipped
- Windows: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=success latency=skipped

Unit tests: 0 of 36446 failed, 0 failing files or specs

End to end: 148 passed, 0 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## verify:windows failures

No check failed.
