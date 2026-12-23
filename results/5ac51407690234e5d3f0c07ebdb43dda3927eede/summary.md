# Windows test of hive-all b05560e: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51317215597

- install: success
- typecheck: success
- unit: failure
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
- Linux: present=yes pages=failure contract=success clippy=success test=success build=success photo=skipped
    npm warn deprecated uuid@9.0.0: uuid@10 and below is no longer supported.  For ESM codebases, update to uuid@latest.  For CommonJS codebases, use uuid@11 (but be aware this version will likely be deprecated in 2028).
    
    added 781 packages in 12s
    [31mfailed to load config from /home/runner/work/beekeeper-ci/beekeeper-ci/native/ui/vite.config.mjs[39m
    [31merror during build:
    Error: Build failed with 1 error:
    
    [31m[UNRESOLVED_ENTRY] [0mCannot resolve entry module native/ui/vite.config.mjs.
    
        at aggregateBindingErrorsIntoJsError (file:///home/runner/work/beekeeper-ci/beekeeper-ci/node_modules/rolldown/dist/shared/error-BJ9uQLIS.mjs:50:18)
        at unwrapBindingResult (file:///home/runner/work/beekeeper-ci/beekeeper-ci/node_modules/rolldown/dist/shared/error-BJ9uQLIS.mjs:20:128)
        at #build (file:///home/runner/work/beekeeper-ci/beekeeper-ci/node_modules/rolldown/dist/shared/rolldown-DWd2aEL4.mjs:146:34)
        at async bundleConfigFile (file:///home/runner/work/beekeeper-ci/beekeeper-ci/node_modules/vite/dist/node/chunks/node.js:38209:12)
        at async bundleAndLoadConfigFile (file:///home/runner/work/beekeeper-ci/beekeeper-ci/node_modules/vite/dist/node/chunks/node.js:38105:18)
        at async loadConfigFromFile (file:///home/runner/work/beekeeper-ci/beekeeper-ci/node_modules/vite/dist/node/chunks/node.js:38066:42)
        at async resolveConfig (file:///home/runner/work/beekeeper-ci/beekeeper-ci/node_modules/vite/dist/node/chunks/node.js:37668:22)
        at async createBuilder (file:///home/runner/work/beekeeper-ci/beekeeper-ci/node_modules/vite/dist/node/chunks/node.js:35245:17)
        at async CAC.<anonymous> (file:///home/runner/work/beekeeper-ci/beekeeper-ci/node_modules/vite/dist/node/cli.js:779:19) {
      errors: [Getter/Setter]
    }[39m
- macOS: present=yes pages=failure contract=skipped clippy=success test=success build=success photo=failure
    app: /Users/runner/work/_temp/1d5fb243-2b3d-4a02-9a32-324569a3d7c0.sh: line 2: native/target/debug/beekeeper: No such file or directory
    npm warn deprecated uuid@9.0.0: uuid@10 and below is no longer supported.  For ESM codebases, update to uuid@latest.  For CommonJS codebases, use uuid@11 (but be aware this version will likely be deprecated in 2028).
    
    added 782 packages in 25s
    [31mfailed to load config from /Users/runner/work/beekeeper-ci/beekeeper-ci/native/ui/vite.config.mjs[39m
    [31merror during build:
    Error: Build failed with 1 error:
    
    [31m[UNRESOLVED_ENTRY] [0mCannot resolve entry module native/ui/vite.config.mjs.
    
        at aggregateBindingErrorsIntoJsError (file:///Users/runner/work/beekeeper-ci/beekeeper-ci/node_modules/rolldown/dist/shared/error-BJ9uQLIS.mjs:50:18)
        at unwrapBindingResult (file:///Users/runner/work/beekeeper-ci/beekeeper-ci/node_modules/rolldown/dist/shared/error-BJ9uQLIS.mjs:20:128)
        at #build (file:///Users/runner/work/beekeeper-ci/beekeeper-ci/node_modules/rolldown/dist/shared/rolldown-DWd2aEL4.mjs:146:34)
        at async bundleConfigFile (file:///Users/runner/work/beekeeper-ci/beekeeper-ci/node_modules/vite/dist/node/chunks/node.js:38209:12)
        at async bundleAndLoadConfigFile (file:///Users/runner/work/beekeeper-ci/beekeeper-ci/node_modules/vite/dist/node/chunks/node.js:38105:18)
        at async loadConfigFromFile (file:///Users/runner/work/beekeeper-ci/beekeeper-ci/node_modules/vite/dist/node/chunks/node.js:38066:42)
        at async resolveConfig (file:///Users/runner/work/beekeeper-ci/beekeeper-ci/node_modules/vite/dist/node/chunks/node.js:37668:22)
        at async createBuilder (file:///Users/runner/work/beekeeper-ci/beekeeper-ci/node_modules/vite/dist/node/chunks/node.js:35245:17)
        at async CAC.<anonymous> (file:///Users/runner/work/beekeeper-ci/beekeeper-ci/node_modules/vite/dist/node/cli.js:779:19) {
      errors: [Getter/Setter]
    }[39m
- Windows: present=yes pages=failure contract=skipped clippy=success test=success build=success photo=failure

Unit tests: 1 of 35609 failed, 6 failing files or specs

End to end: 114 passed, 5 failed, 0 flaky, 2 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)

## tests/unit/main/studio/scroll/stitch.test.ts (unit, 1 failing)
- the long picture draws a side bar once, with its background below, and the page beside it whole: AssertionError: expected false to be true // Object.is equality | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/studio/scroll/stitch.test.ts:192:7 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:1632:35 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:26 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:3338:20 | at new Promise (<anonymous>)

## tests/e2e/basics.spec.ts (e2e, 1 failing)
- fires a reminder and an alarm: Error: The effect did not come. The bar showed: REMINDER 0:00 Stretch Reminder - now Dismiss Ask Beekeeper timer

## tests/e2e/basics.spec.ts (e2e, 1 failing)
- opens the browser for "search the web for beekeeper smoke test": Error: The effect did not come. The bar showed:

## tests/e2e/basics.spec.ts (e2e, 1 failing)
- opens the browser for "play lofi beats on youtube": Error: The effect did not come. The bar showed:

## tests/e2e/basics.spec.ts (e2e, 1 failing)
- "open notepad" opens it, "close notepad" closes it: Test timeout of 240000ms exceeded.

## tests/e2e/fileChanges.spec.ts (e2e, 1 failing)
- [TO-08] moves a copy to the Recycle Bin after a yes, and leaves the file that stays: Error: Command failed: whoami /user | whoami: extra operand '/user' | Try 'whoami --help' for more information.

## verify:windows failures

No check failed.
