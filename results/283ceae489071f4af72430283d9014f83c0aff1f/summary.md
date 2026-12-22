# Windows test of hive-all 1ae1700: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51036572396

- install: success
- typecheck: success
- unit: failure
- windows: failure
- installer: success
- e2e: success

Unit tests: 18 of 32958 failed, 6 failing files or specs

## tests/unit/renderer/assistant/voiceSystem.test.ts (unit, 1 failing)
- the voice system: every walk through it never has two microphones open, shows the indicator only while one is open, sends each request once, sends none that a stop took back, and gives the words of a capture that was for a question to that question and to nothing else: Error: Test timed out in 20000ms. | If this is a long-running test, pass a timeout value as the last argument or configure it globally with "testTimeout". | at task (file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2700:43)

## tests/unit/main/durableMoveWiring.test.ts (unit, 2 failing)
- the files of the memory, as the factory makes them are renamed as before off Windows, and the native module is not loaded: MemoryWriteError: memory.bin was put in place, and it is not known that it is kept (EPERM) | at DiskMemoryFiles.putInPlace (D:/a/beekeeper-ci/beekeeper-ci/src/main/memory/diskFiles.ts:191:13) | at DiskMemoryFiles.write (D:/a/beekeeper-ci/beekeeper-ci/src/main/memory/diskFiles.ts:143:7)
- the files of the workflows, as the factory makes them are renamed as before off Windows, and by the rename of a file system that was given: WorkflowWriteError: workflows.json was put in place, and it is not known that it is kept (EPERM) | at DiskWorkflowFiles.put (D:/a/beekeeper-ci/beekeeper-ci/src/main/workflows/diskFiles.ts:376:13) | at DiskWorkflowFiles.write (D:/a/beekeeper-ci/beekeeper-ci/src/main/workflows/diskFiles.ts:239:7)

## tests/unit/main/drive/spawnSidecar.test.ts (unit, 1 failing)
- ending a program and what it started has the way of ending a tree do it, by the id of the process, in place of a signal to the process alone: AssertionError: expected 'exited with code 1' to be 'ended by SIGKILL' // Object.is equality | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/drive/spawnSidecar.test.ts:163:24 | at process.processTicksAndRejections (node:internal/process/task_queues:104:5)

## tests/unit/main/system/clipboardFiles.test.ts (unit, 6 failing)
- the files of the clipboard history, over a disk that can refuse writes a file and reads it back, making the folder first, and flushes before it puts the file in place: AssertionError: expected [ '\data\clipboard\clipboard.bin' ] to deeply equal [ '/data/clipboard/clipboard.bin' ] | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/system/clipboardFiles.test.ts:152:34 | at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
- the files of the clipboard history, over a disk that can refuse writes through a temporary file of its own name, so that a reader sees the old file or the new one: AssertionError: expected '\data\clipboard\clipboard.key.2021222…' to match /\/c…/clipboard\.key\.[0-9a-f]{12}\.tmp$ | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/system/clipboardFiles.test.ts:161:26 | at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
- the files of the clipboard history, over a disk that can refuse keeps the old file and removes the temporary one when the new one cannot be put in place: AssertionError: expected [ '\data\clipboard\clipboard.bin' ] to deeply equal [ '/data/clipboard/clipboard.bin' ] | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/system/clipboardFiles.test.ts:171:34 | at process.processTicksAndRejections (node:internal/process/task_queues:104:5)

## tests/unit/main/system/win32Move.test.ts (unit, 3 failing)
- the memory files over the move of Windows flushes the folder of the memory after the move that was made, once for each write, and not after a move that was refused: AssertionError: expected [ Array(1) ] to deeply equal [ Array(1) ] | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/system/win32Move.test.ts:736:27 | at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20
- the memory files over the move of Windows keeps the write, and says nothing of an outcome that is not known, when Windows will not let the folder be opened for writing (the Windows error 5): the new file is in place, and so is the one after it: AssertionError: expected [ Array(1) ] to deeply equal [ Array(1) ] | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/system/win32Move.test.ts:777:29 | at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20
- the memory files over the move of Windows keeps the write, and says nothing of an outcome that is not known, when Windows will not let the folder be flushed (the Windows error 5): the new file is in place, and so is the one after it: AssertionError: expected [ Array(1) ] to deeply equal [ Array(1) ] | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/system/win32Move.test.ts:777:29 | at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20

## tests/unit/main/hive/doctor/toolsReport.test.ts (unit, 5 failing)
- a report of what the doctor found makes no file when Stop is pressed while the folder is looked at: AssertionError: expected false to be true // Object.is equality | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/hive/doctor/toolsReport.test.ts:173:22 | at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20
- a report of what the doctor found makes no file when read-only mode is switched on while the folder is looked at: AssertionError: expected false to be true // Object.is equality | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/hive/doctor/toolsReport.test.ts:173:22 | at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20
- a report of what the doctor found makes no file when “Suggest only” is switched on while the folder is looked at: AssertionError: expected false to be true // Object.is equality | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/hive/doctor/toolsReport.test.ts:173:22 | at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20

## verify:windows
- Summary: 103 rows: 23 PASS, 6 FAIL, 0 SKIPPED, 74 MANUAL
| VI-09 | Summarize active windows and webpages | FAIL | 1 passed, 1 failed | a check failed: see Failures |
| VI-10 | Identify relevant application controls | FAIL | 399 passed, 4 failed | a check failed: see Failures |
| AG-07 | The Developer Bee reads a project folder | FAIL | 3 passed, 1 failed | a check failed: see Failures |
| DO-03 | Network connectivity troubleshooting | FAIL | 1 failed | a check failed: see Failures |
| DO-08 | Startup application analysis | FAIL | 2 passed, 1 failed | a check failed: see Failures |
| TO-10 | Window management and arrangement | FAIL | 4 passed, 1 failed | a check failed: see Failures |
- **FAIL**: an automated check failed: its message is under Failures.