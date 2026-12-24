# Windows test of hive-all f314779: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51526766264

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
- Linux: present=yes pages=success contract=success clippy=failure test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped latency=skipped
    error: constant `CHUNK_MS` is never used
      --> app/src/listen.rs:36:7
       |
    36 | const CHUNK_MS: u32 = 20;
       |       ^^^^^^^^
       |
       = note: `-D dead-code` implied by `-D warnings`
       = help: to override `-D warnings` add `#[expect(dead_code)]` or `#[allow(dead_code)]`
    
    error: constant `BEFORE_MS` is never used
      --> app/src/listen.rs:38:7
       |
    38 | const BEFORE_MS: u32 = 200;
       |       ^^^^^^^^^
    
    error: constant `WAKE_WAITS` is never used
      --> app/src/listen.rs:40:7
       |
    40 | const WAKE_WAITS: Duration = Duration::from_secs(3);
       |       ^^^^^^^^^^
    
    error: constant `LONGEST_REREAD` is never used
      --> app/src/listen.rs:42:7
       |
    42 | const LONGEST_REREAD: usize = 30 * 16_000;
       |       ^^^^^^^^^^^^^^
    
    error: enum `Heard` is never used
      --> app/src/listen.rs:47:10
       |
    47 | pub enum Heard {
       |          ^^^^^
    
    error: constant `RUN` is never used
      --> app/src/listen.rs:62:7
       |
    62 | const RUN: u8 = 0;
       |       ^^^
    
    error: constant `FINISH` is never used
      --> app/src/listen.rs:63:7
       |
    63 | const FINISH: u8 = 1;
       |       ^^^^^^
    
    error: constant `CANCEL` is never used
      --> app/src/listen.rs:64:7
       |
    64 | const CANCEL: u8 = 2;
       |       ^^^^^^
    
    error: struct `Session` is never constructed
      --> app/src/listen.rs:67:12
       |
    67 | pub struct Session(Arc<AtomicU8>);
       |            ^^^^^^^
    
    error: methods `finish` and `cancel` are never used
      --> app/src/listen.rs:71:12
       |
- macOS: present=yes pages=success contract=skipped clippy=failure test=success build=success photo=success vosk=success sherpa=success bundle=skipped latency=skipped
    error: constant `CHUNK_MS` is never used
      --> app/src/listen.rs:36:7
       |
    36 | const CHUNK_MS: u32 = 20;
       |       ^^^^^^^^
       |
       = note: `-D dead-code` implied by `-D warnings`
       = help: to override `-D warnings` add `#[expect(dead_code)]` or `#[allow(dead_code)]`
    
    error: constant `BEFORE_MS` is never used
      --> app/src/listen.rs:38:7
       |
    38 | const BEFORE_MS: u32 = 200;
       |       ^^^^^^^^^
    
    error: constant `WAKE_WAITS` is never used
      --> app/src/listen.rs:40:7
       |
    40 | const WAKE_WAITS: Duration = Duration::from_secs(3);
       |       ^^^^^^^^^^
    
    error: constant `LONGEST_REREAD` is never used
      --> app/src/listen.rs:42:7
       |
    42 | const LONGEST_REREAD: usize = 30 * 16_000;
       |       ^^^^^^^^^^^^^^
    
    error: enum `Heard` is never used
      --> app/src/listen.rs:47:10
       |
    47 | pub enum Heard {
       |          ^^^^^
    
    error: constant `RUN` is never used
      --> app/src/listen.rs:62:7
       |
    62 | const RUN: u8 = 0;
       |       ^^^
    
    error: constant `FINISH` is never used
      --> app/src/listen.rs:63:7
       |
    63 | const FINISH: u8 = 1;
       |       ^^^^^^
    
    error: constant `CANCEL` is never used
      --> app/src/listen.rs:64:7
       |
    64 | const CANCEL: u8 = 2;
       |       ^^^^^^
    
    error: struct `Session` is never constructed
      --> app/src/listen.rs:67:12
       |
    67 | pub struct Session(Arc<AtomicU8>);
       |            ^^^^^^^
    
    error: methods `finish` and `cancel` are never used
      --> app/src/listen.rs:71:12
       |

Unit tests: 0 of 36572 failed, 2 failing files or specs

End to end: 151 passed, 2 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## tests/e2e/assistant.spec.ts (e2e, 1 failing)
- [TO-10] [TO-16] puts the window of a named program on the left half and back, and keeps it away while focus is on: Error: expect(received).toBe(expected) // Object.is equality | Expected: true | Received: false | Call Log: | - Timeout 15000ms exceeded while waiting on the predicate

## tests/e2e/basics.spec.ts (e2e, 1 failing)
- "open youtube in brave browser" spoken opens YouTube in Brave: Error: The effect did not come. The bar showed:  Heard: "open you tube and brave browser" -> open-app: Opening Brave. Running: brave brave Welcome to Brave - Brave

## verify:windows failures

No check failed.
