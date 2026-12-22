# Windows test of hive-all 26fefb8: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51060753434

- install: success
- typecheck: success
- unit: failure
- windows: failure
- installer: success
- e2e: success

Unit tests: 1 of 33341 failed, 1 failing files or specs

## tests/unit/renderer/settings/networkList.test.tsx (unit, 1 failing)
- the list of what can use the internet, in Settings > Privacy has an entry for every row of the table of PRIVACY.md, and a row that has none fails here: AssertionError: PRIVACY.md lists "Summaries of documents (optional)" and the page has no name for it: expected undefined to be defined | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/renderer/settings/networkList.test.tsx:65:82 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:1632:35 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:26 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:3338:20 | at new Promise (<anonymous>)

## verify:windows failures

**VI-09: Summarize active windows and webpages** (check: [VI-09, VI-10] reads the window that it was asked for, with its title, and gets into it)

```
Error: The throw-away window could not be read: Reading what is in a window is not available on this PC.
The helper's log:
debug: PowerShell script ui-tree finished in 780 ms
warn: A window could not be read SystemError (unsupported) | at parseScriptReply (D:/a/beekeeper-ci/beekeeper-ci/src/main/system/powershell.ts:150:9) | at Object.run (D:/a/beekeeper-ci/beekeeper-ci/src/main/system/powershell.ts:192:14) | at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
    at failed (D:/a/beekeeper-ci/beekeeper-ci/tests/windows/uiTree.windows.test.ts:87:7)
    at D:/a/beekeeper-ci/beekeeper-ci/tests/windows/uiTree.windows.test.ts:94:78
    at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
    at D:/a/beekeeper-ci/beekeeper-ci/tests/windows/uiTree.windows.test.ts:113:33
    at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20
```

**VI-09: Summarize active windows and webpages** (check: [VI-09] gives the words of a plain box, or says that words were left out)

```
The same message as for the check "[VI-09, VI-10] reads the window that it was asked for, with its title, and gets into it".
```

**VI-10: Identify relevant application controls** (check: [VI-09, VI-10] reads the window that it was asked for, with its title, and gets into it)

```
The same message as for the check "[VI-09, VI-10] reads the window that it was asked for, with its title, and gets into it".
```

**VI-10: Identify relevant application controls** (check: [VI-10] reads the window whole: no step of the walk failed and no limit was reached)

```
The same message as for the check "[VI-09, VI-10] reads the window that it was asked for, with its title, and gets into it".
```

**VI-10: Identify relevant application controls** (check: [VI-10] lists the button Press me as a button, and the boxes by their names)

```
The same message as for the check "[VI-09, VI-10] reads the window that it was asked for, with its title, and gets into it".
```

**VI-10: Identify relevant application controls** (check: [VI-10] gives every control a place on the screen with a size above zero)

```
The same message as for the check "[VI-09, VI-10] reads the window that it was asked for, with its title, and gets into it".
```

**VI-10: Identify relevant application controls** (check: [VI-10] never gives a word of a password box, and lists it by its kind and its place alone)

```
The same message as for the check "[VI-09, VI-10] reads the window that it was asked for, with its title, and gets into it".
```

**VI-10: Identify relevant application controls** (check: [VI-10] never gives a word of a box that is named PIN with a character that cannot be seen in the name, and lists it by its kind and its place alone)

```
The same message as for the check "[VI-09, VI-10] reads the window that it was asked for, with its title, and gets into it".
```

**VI-10: Identify relevant application controls** (check: [VI-10] never gives the start of a one-line box that was scrolled past it)

```
The same message as for the check "[VI-09, VI-10] reads the window that it was asked for, with its title, and gets into it".
```

**AG-07: The Developer Bee reads a project folder** (check: [AG-07] reads a file of the folder, and refuses what is reached through a junction, is hidden or has two names)

```
AssertionError: expected { ok: false, reason: 'secret' } to deeply equal { ok: false, reason: 'link' }
    at D:/a/beekeeper-ci/beekeeper-ci/tests/windows/developer.windows.test.ts:82:52
    at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20
```

**DO-10: Explain system errors in simple language** (check: [DO-10] explains only system error numbers that Windows knows)

```
AssertionError: expected '12002\r\n12007\r\n12029\r\n12030' to be '' // Object.is equality
    at D:/a/beekeeper-ci/beekeeper-ci/tests/windows/doctor.windows.test.ts:734:32
    at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:1632:35
    at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:26
    at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:3338:20
    at new Promise (<anonymous>)
    at runWithCancel (file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:3333:10)
    at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:3318:20
    at new Promise (<anonymous>)
    at runWithTimeout (file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:3276:10)
    at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:3922:64
```
