# Windows verification report

- Date: 2026-12-22T17:04:28.617Z
- Platform: win32
- Windows version: Windows Server 2025 Datacenter (10.0.26100)
- Node.js: v24.24.0
- Summary: 120 rows: 44 PASS, 4 FAIL, 1 SKIPPED, 71 MANUAL

| Row | Title | Status | Automated checks | Notes |
| --- | --- | --- | --- | --- |
| DR-01 | Control the entire Windows desktop through voice or text | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| DR-03 | Execute complex, multi-step tasks across applications | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| DR-07 | Change instructions while a task is running | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| DR-08 | Pause, resume and cancel ongoing tasks | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| DR-14 | Real-time execution progress | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| UX-07 | Real-time execution timeline | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| UX-08 | Expandable task progress panel | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| DR-02 | Click, type, scroll, drag and navigate applications | PASS | 3 passed | the remaining steps of the checklist are manual |
| DR-04 | Understand live screen changes during execution | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| DR-05 | Dedicated AI cursor showing where Beekeeper is interacting | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| DR-06 | Live visual highlighting of buttons, fields and menus | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| DR-09 | Instant manual takeover through mouse or keyboard | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| DR-10 | Automatically detect failed actions and attempt recovery | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| DR-11 | Verify that requested tasks have actually been completed | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| DR-12 | Intelligent selection between direct system actions and visual computer control | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| DR-13 | Multi-monitor support | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| DR-15 | Guide-only mode without taking control of the computer | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| VI-01 | Translate a selection in place | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| VI-03 | Search selected images, objects and products | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| VI-07 | Explain error messages and code | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| VI-08 | Understand graphs, documents and diagrams | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| VI-09 | Summarize active windows and webpages | FAIL | 1 passed, 1 failed | a check failed: see Failures |
| VI-10 | Identify relevant application controls | FAIL | 402 passed, 5 failed | a check failed: see Failures |
| VI-11 | Draw live arrows, annotations and highlights on the desktop | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| VI-12 | Automatically understand the active application's context | PASS | 2 passed | the remaining steps of the checklist are manual |
| VI-13 | Provide interactive, step-by-step visual guidance | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| LV-01 | Custom "Hey Beekeeper" wake word | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| LV-02 | Talk over an answer (Interrupt by talking) | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| LV-03 | A conversation that listens again after every answer | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| LV-05 | A stop wins over what is still on its way | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| LV-06 | Talk to Beekeeper while a task runs | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| LV-14 | Maintain conversation context across tasks (across a restart) | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| ME-01 | Persistent long-term memory | PASS | 10 passed | the remaining steps of the checklist are manual |
| ME-02 | Remember user preferences and habits | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| ME-04 | Remember successful and failed tasks | PASS | 3 passed | the remaining steps of the checklist are manual |
| ME-05 | Remember project locations and frequently used applications | PASS | 2 passed | the remaining steps of the checklist are manual |
| ME-07 | Learn preferred ways of completing tasks | PASS | 1 passed | the remaining steps of the checklist are manual |
| ME-13 | Automatic memory consolidation | PASS | 1 passed | the remaining steps of the checklist are manual |
| ME-14 | Personalized recommendations based on previous interactions | PASS | 1 passed | the remaining steps of the checklist are manual |
| ME-03 | Remember previous conversations | PASS | 1 passed | the remaining steps of the checklist are manual |
| ME-09 | Searchable personal memory timeline | PASS | 1 passed | the remaining steps of the checklist are manual |
| ME-08 | Contextual memory retrieval during execution | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| ME-10 | User-editable memories | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| ME-11 | Delete or forget specific information | PASS | 2 passed | the remaining steps of the checklist are manual |
| ME-12 | Temporary conversations without memory retention | PASS | 1 passed | the remaining steps of the checklist are manual |
| UX-12 | Memory management dashboard | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| LE-03 | Keep a task as a workflow, and the window that asks | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| UX-13 | Delete a workflow, delete them all, repair the list, start it again | PASS | 4 passed | the remaining steps of the checklist are manual |
| LE-14 | The history of the runs, and the step that did not work (with LE-16) | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| LE-12 | Take a workflow out to a file, and bring one in | PASS | 3 passed | the remaining steps of the checklist are manual |
| LE-13 | A workflow with values | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| LE-15 | Put back what the last run of a workflow changed | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| LE-05 | A workflow from words | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| LE-10 | A step that did not work is tried once more | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| LE-07 | A workflow offered at its time | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| LE-06 | A voice command for a workflow | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| AG-09 | The Queen hands parts of a task to bees (with AG-01, AG-02, AG-03, AG-05, AG-13 and AG-15) | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| AG-03 | The Scout Bee reads a web page | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| AG-08 | The Guardian Bee gives each step a second look | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| AG-14 | Bees of your own | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| AG-07 | The Developer Bee reads a project folder | PASS | 9 passed | the remaining steps of the checklist are manual |
| AG-04 | The Vision Bee looks at the screen | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| AG-17 | Plug-ins of agent tools | PASS | 2 passed | the remaining steps of the checklist are manual |
| DO-02 | CPU, memory, GPU and disk analysis | PASS | 1 passed | the remaining steps of the checklist are manual |
| DO-06 | Identify resource-intensive applications | PASS | 1 passed | the remaining steps of the checklist are manual |
| DO-07 | Identify problematic background processes | PASS | 1 passed | the remaining steps of the checklist are manual |
| DO-12 | Recommend evidence-based solutions | PASS | 1 passed | the remaining steps of the checklist are manual |
| DO-13 | Execute approved troubleshooting actions | PASS | 1 passed | the remaining steps of the checklist are manual |
| DO-14 | Verify whether a fix worked | PASS | 1 passed | the remaining steps of the checklist are manual |
| DO-03 | Network connectivity troubleshooting | PASS | 1 passed | the remaining steps of the checklist are manual |
| DO-04 | DNS and internet diagnostics | PASS | 1 passed | the remaining steps of the checklist are manual |
| DO-05 | Windows Event Log analysis | PASS | 2 passed | the remaining steps of the checklist are manual |
| DO-08 | Startup application analysis | PASS | 5 passed | the remaining steps of the checklist are manual |
| DO-09 | Windows service diagnostics | PASS | 1 passed | the remaining steps of the checklist are manual |
| DO-10 | Explain system errors in simple language | PASS | 1 passed | the remaining steps of the checklist are manual |
| DO-15 | Generate detailed diagnostic reports | PASS | 1 passed | the remaining steps of the checklist are manual |
| UX-14 | The health view on the Doctor page (with DO-01) | PASS | 1 passed | the remaining steps of the checklist are manual |
| DO-16 | What the doctor remembers | PASS | 1 passed | the remaining steps of the checklist are manual |
| DO-17 | Notices when something needs attention | PASS | 1 passed | the remaining steps of the checklist are manual |
| DO-11 | What kept happening over time | PASS | 1 passed | the remaining steps of the checklist are manual |
| GU-01 | Explicit microphone and screen capture permissions | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| GU-02 | Visible microphone and screen activity indicators | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| GU-04 | Emergency stop independent of AI reasoning | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| GU-05 | Application-specific access permissions | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| GU-06 | Exclude sensitive applications from screen capture | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| GU-07 | Password and sensitive information protection | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| GU-09 | Protection against malicious instructions found on websites and documents | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| GU-10 | Read-only assistant mode | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| GU-11 | Configurable autonomy levels | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| GU-12 | Complete action audit history | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| GU-14 | Private sessions | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| TO-02 | Natural-language file and folder search | PASS | 4 passed | the remaining steps of the checklist are manual |
| TO-06 | Intelligent file organization | PASS | 7 passed | the remaining steps of the checklist are manual |
| TO-07 | Bulk file renaming | PASS | 2 passed | the remaining steps of the checklist are manual |
| TO-08 | Duplicate file detection | PASS | 2 passed | the remaining steps of the checklist are manual |
| TO-09 | Download folder organization | PASS | 1 passed | the remaining steps of the checklist are manual |
| TO-13 | Document summarization | PASS | 3 passed | the remaining steps of the checklist are manual |
| TO-19 | Universal search | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| TO-01 | Command palette | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| TO-04 | Smart clipboard history | PASS | 6 passed | the remaining steps of the checklist are manual |
| TO-05 | Rewrite, summarize and translate clipboard content | PASS | 1 passed | the remaining steps of the checklist are manual |
| TO-18 | Cross-application content transfer | FAIL | 1 failed | a check failed: see Failures |
| TO-10 | Window management and arrangement | PASS | 5 passed | the remaining steps of the checklist are manual |
| TO-11 | Custom workspace presets | PASS | 1 passed | the remaining steps of the checklist are manual |
| TO-16 | Focus mode | PASS | 2 passed | the remaining steps of the checklist are manual |
| UX-10 | The dashboard | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| UX-15 | How a task went, in the History | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| UX-17 | Accent color | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| GU-18 | Action previews and supported rollback mechanisms | SKIPPED | 3 skipped | the checks did not run (they run only on Windows, with BEEKEEPER_WINDOWS_VERIFY=1) |
| AI-01 | Support multiple AI providers | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| AI-04 | Automatic model selection based on task requirements | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| AI-05 | Fast and advanced reasoning modes | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| AI-06 | Separate capabilities for voice, vision and reasoning | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| AI-07 | Automatic provider fallback | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| AI-09 | Model usage and cost monitoring | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| AI-10 | Configurable spending limits | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| AI-11 | Custom AI instructions and personalities | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| PV-01 | What deleting the Beekeeper folder removes | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| PV-02 | What the logs hold of a task | MANUAL | none | no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence |
| WIN-HELPERS | Helper scripts of the app and the code of the checks | FAIL | 32 passed, 1 failed | a check failed: see Failures |

## Failures

**VI-09: Summarize active windows and webpages** (check: [VI-09] gives the words of a plain box, or says that words were left out)

```
AssertionError: The words of the plain box were neither read nor said to be left out: expected false to be true // Object.is equality
    at D:/a/beekeeper-ci/beekeeper-ci/tests/windows/uiTree.windows.test.ts:218:96
    at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
```

**VI-10: Identify relevant application controls** (check: [VI-10] can be registered, without which a classic box is read as a pane)

```
AssertionError: System.Management.Automation.MethodInvocationException: Exception calling "RegisterClientSideProviders" with "1" argument(s): "Object reference not set to an instance of an object." ---> System.NullReferenceException: Object reference not set to an instance of an object.
   at MS.Internal.Automation.ProxyManager.LoadDefaultProxies()
   at MS.Internal.Automation.ProxyManager.RegisterWindowHandlers(ClientSideProviderDescription[] proxyInfo)
   at CallSite.Target(Closure , CallSite , Type , Object )
   --- End of inner exception stack trace ---
   at System.Management.Automation.ExceptionHandlingOps.CheckActionPreference(FunctionContext funcContext, Exception exception)
   at System.Management.Automation.Interpreter.ActionCallInstruction`2.Run(InterpretedFrame frame)
   at System.Management.Automation.Interpreter.EnterTryCatchFinallyInstruction.Run(InterpretedFrame frame)
   at System.Management.Automation.Interpreter.EnterTryCatchFinallyInstruction.Run(InterpretedFrame frame)

#< CLIXML
<Objs Version="1.1.0.1" xmlns="http://schemas.microsoft.com/powershell/2004/04"><Obj S="progress" RefId="0"><TN RefId="0"><T>System.Management.Automation.PSCustomObject</T><T>System.Object</T></TN><MS><I64 N="SourceId">1</I64><PR N="Record"><AV>Preparing modules for first use.</AV><AI>0</AI><Nil /><PI>-1</PI><PC>-1</PC><T>Completed</T><SR>-1</SR><SD> </SD></PR></MS></Obj></Objs>: expected 'System.Management.Automation.MethodIn…' to be 'registered' // Object.is equality
    at D:/a/beekeeper-ci/beekeeper-ci/tests/windows/uiTree.windows.test.ts:50:63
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

**VI-10: Identify relevant application controls** (check: [VI-10] lists the button Press me as a button, and the boxes by their names)

```
AssertionError: expected 'pane' to be 'button' // Object.is equality
    at D:/a/beekeeper-ci/beekeeper-ci/tests/windows/uiTree.windows.test.ts:177:26
    at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
```

**VI-10: Identify relevant application controls** (check: [VI-10] never gives a word of a password box, and lists it by its kind and its place alone)

```
AssertionError: The controls that were read: Press me (pane): expected [ …(2) ] to deeply equal []
    at D:/a/beekeeper-ci/beekeeper-ci/tests/windows/uiTree.windows.test.ts:230:7
    at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
```

**VI-10: Identify relevant application controls** (check: [VI-10] never gives a word of a box that is named PIN with a character that cannot be seen in the name, and lists it by its kind and its place alone)

```
AssertionError: The controls that were read: Press me (pane): expected [ …(2) ] to deeply equal []
    at D:/a/beekeeper-ci/beekeeper-ci/tests/windows/uiTree.windows.test.ts:239:7
    at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
```

**VI-10: Identify relevant application controls** (check: [VI-10] never gives the start of a one-line box that was scrolled past it)

```
AssertionError: expected false to be true // Object.is equality
    at D:/a/beekeeper-ci/beekeeper-ci/tests/windows/uiTree.windows.test.ts:252:82
    at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
```

**TO-18: Cross-application content transfer** (check: [TO-18] tells a console window by its class, which is never pasted into, and reads the elevation of its own process)

```
AssertionError: the console window is on the screen: expected undefined to be defined
    at D:/a/beekeeper-ci/beekeeper-ci/tests/windows/tools2/pasteTarget.windows.test.ts:33:61
    at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20
```

**WIN-HELPERS: Helper scripts of the app and the code of the checks** (check: [WIN-HELPERS] tests/windows/volumeUndo.windows.test.ts did not end cleanly)

```
Vitest did not say why.
```

## Observations

What a check saw where Windows may differ. None of it is a failure.

- VI-09, [VI-09] gives the words of a plain box, or says that words were left out: A text box of Windows gave no words of what is in view, only its value, which the helper does not read (the boxes that gave words: none). Words left out: false.
- ME-01, [ME-01] writes the new file when another program has the old one open for half a second: Windows refuses the replacement at first, and the write tries again: The write was held up for 676 ms by a file that was held for 500 ms.
- ME-01, [ME-01] gives up when another program has the old file open for three seconds: the write fails as an I/O error after about a second and a quarter, the old file is as it was, and no temporary file is left: The write failed after 1285 ms: memory.bin could not be written (EPERM).
- ME-01, [ME-01] puts the files in place with MoveFileExW and write-through and flushes the folder after it (the move that is on the disk when it returns): it replaces a file and reads it back, waits for a program that has the old file open for half a second, and leaves no temporary file: The move that writes through was held up for 657 ms by a file that was held for 500 ms.
- ME-01, [ME-01] puts the files in place with MoveFileExW and write-through and flushes the folder after it (the move that is on the disk when it returns): it replaces a file and reads it back, waits for a program that has the old file open for half a second, and leaves no temporary file: The folder of the memory was flushed after each of the 4 moves.
- ME-01, [ME-01] does not mistake a file that another program holds for no file: reading it fails, and the memory says that it is not available, until the other program lets go: Reading a file that another program holds failed with EBUSY, and the memory said "unavailable".
- ME-11, [ME-11] puts the memory aside while another program has a file of it open: it either fails as an I/O error or moves the whole folder, and loses nothing: Windows refused to rename the folder while another program had a file of it open: starting again failed as an I/O error and nothing was lost.

## Manual checks

No program can make these checks: a person does, with the steps below, and what they find is the only evidence for what they cover. They were not run here.

### VI-12: Automatically understand the active application's context

**the name of the program that was in front is told to a task only when the user switched it on and Guardian always allows the screen**

1. In Settings > AI switch **Plan tasks**, **Let tasks use the screen** and **Tell tasks which program you were in** on, and set Guardian’s **Your screen** to **Always**. Start Beekeeper again and show the bar once.
2. Click into Notepad, open the bar and ask `check which program I was just in and say it in one word, without looking at the screen`.
3. Click the empty desktop, open the bar and ask the same.
4. Click into a Command Prompt, open the bar and ask the same.
5. Set Guardian’s **Your screen** to **Ask for each task**, click into Notepad and ask again.

Expected: From Notepad the answer is "Notepad" and the card of the task says "Told the model which program was in front: Notepad.". From the desktop, from the Command Prompt and with "Ask for each task" the card says nothing of a program, and the answer does not claim one.

### ME-01: Persistent long-term memory

**the key of the memory is sealed by Windows (DPAPI) and opened again after the packaged app is restarted**

1. Install the packaged app (the installer that `npm run dist` makes, not `npm run dev`) and start it. In Settings > Memory switch the memory on.
2. Say to the bar: `remember that I like tea`. It answers that it will remember that.
3. Open the folder `memory` in the user-data folder of the app (`%APPDATA%\Beekeeper`, unless the environment variable `BEEKEEPER_USER_DATA` names another). It holds `memory.key` and `memory.bin` and nothing else. Write down the SHA-256 of both: `Get-FileHash -Algorithm SHA256 memory.key, memory.bin`. Open `memory.key` in Notepad: it is one long line of letters and digits (the key as Windows sealed it), and not 44 characters.
4. Quit Beekeeper from its tray icon (Quit) and look in Task Manager that no Beekeeper process is left. Start it again and open Settings > Memory.

Expected: The page lists "I like tea" and says that the memory is ready, and nothing was asked of the user. The two files have the same hashes as before the restart.

**a copy of the memory folder that another Windows user opens is told as a memory that Beekeeper cannot open, and nothing in it is changed**

1. With a memory that holds something (as in the check above), quit Beekeeper and copy the whole `memory` folder to a place that another Windows user can read, for instance `C:\Users\Public\memory-copy`. Write down the SHA-256 of its two files.
2. Sign in to Windows as another user (a local test user will do), start Beekeeper once and quit it, so that it has a user-data folder of its own.
3. Copy `memory.key` and `memory.bin` from the copy into the `memory` folder of that user-data folder (`%APPDATA%\Beekeeper\memory`; make the folder by hand if it is not there). Start Beekeeper, switch the memory on in Settings > Memory and open the page.
4. Press Start again, if the page offers it.

Expected: The page says "Beekeeper cannot open its memory" (the key was sealed for another Windows user), lists nothing, and nothing that it does changes the two files: their hashes are those of the copy, and no other file is in the folder. Start again puts the files aside in a folder next to it whose name ends in `.old`, and deletes nothing.

**an antivirus or the indexer that holds the file for a moment does not make a memory be lost or be refused for good**

1. In Settings > Memory switch the memory on. Open Windows Security > Virus & threat protection > Scan options > Custom scan, choose the user-data folder of the app (`%APPDATA%\Beekeeper`) and start the scan. (Where another antivirus is installed, scan that folder with it. To try the indexer, add the folder in Indexing Options > Modify and let it index.)
2. While it runs, say ten different things to the bar, one after the other (`remember that my cat is called Mia`, `remember that my desk is by the window`, and so on).
3. When the scan has ended, open Settings > Memory. Quit Beekeeper, start it and open the page again. Look in the `memory` folder.

Expected: Each of the ten answers says that it was kept, and all ten are listed before and after the restart. The folder holds `memory.key` and `memory.bin` only (the leftover of a write that was cut off is removed at the next start). The app waits about a second and a quarter for a file that is held: if an answer says that it could not be kept, write down which program was scanning and for how long. That is a finding and not a pass.

**a user-data folder in a folder that OneDrive synchronises, or on a network drive, keeps the memory**

1. OneDrive: make the folder `%USERPROFILE%\OneDrive\BeekeeperData`. Quit Beekeeper and start it from a PowerShell window in which the user-data folder is that one: `$env:BEEKEEPER_USER_DATA = "$env:USERPROFILE\OneDrive\BeekeeperData"`, then start `Beekeeper.exe` from that same window.
2. Switch the memory on and say ten things to remember. Wait until OneDrive says that it is up to date. Quit Beekeeper and start it the same way again.
3. Network drive: do the same in a folder of a shared drive, once through a mapped drive (`$env:BEEKEEPER_USER_DATA = "Z:\BeekeeperData"`) and once through a network path (`$env:BEEKEEPER_USER_DATA = "\\server\share\BeekeeperData"`).

Expected: In each place the ten memories are kept and are listed again after the restart, and the folder holds `memory.key` and `memory.bin` only. Where a place does not work, the page says that the memory could not be kept or is not available, and no memory that was kept before is lost: write down the place (OneDrive, a mapped drive, a network path), the kind of share (a Windows PC, a NAS, the SMB version) and the words of the page.

### ME-04: Remember successful and failed tasks

**how a task ended is kept only when "Learn from how I use Beekeeper" is on, and the key is sealed by Windows (DPAPI)**

1. Install the packaged app (the installer that `npm run dist` makes, not `npm run dev`) and start it. In Settings > Memory leave "Learn from how I use Beekeeper" off. Switch on the Queen in Settings > AI and give her a model.
2. Ask the bar for something that needs a task ("what is my battery level and then lock nothing"), and let it end. Look in the user-data folder of the app (`%APPDATA%\Beekeeper`): there is no folder `learned`.
3. In Settings > Memory switch "Learn from how I use Beekeeper" on. Ask for the same task again and let it end. The page lists "1 task" and the kind of work in words, and no word of what you asked.
4. Open `%APPDATA%\Beekeeper\learned`. It holds `memory.key` and `memory.bin` and nothing else. Open `memory.key` in Notepad: it is one long line of letters and digits (the key as Windows sealed it), and not 44 characters. Quit Beekeeper from its tray icon and start it again.
5. Start a private session (Settings > Guardian), ask for a task and let it end, then end the private session.

Expected: The page still lists "1 task" after the restart (the key was opened again by Windows), the two files exist only after the switch was on, and the task of the private session is not listed. "Forget how my tasks ended" empties the list and asks first.

### ME-05: Remember project locations and frequently used applications

**the folders of the documents are found where Windows keeps them, also when they are on OneDrive or on a share, and the apps are counted as they are opened**

1. In Settings > Memory switch "Learn from how I use Beekeeper" on. Say `open notepad` three times (close Notepad between), and look at "Apps that you open".
2. Say `open code` (or two or three letters that more than one app of this PC begins with): the card "Which one did you mean?" shows the apps. Press the app that is not first, and do it three times. The next time that you say the same words, it asks again and the app that you pressed is first.
3. Switch "Look for files and folders" on in Settings > Tools. Say `find budget` (or the name of a file that is in a folder of your Documents; for a PC whose Documents folder is kept on OneDrive or on a network share, one that is in it) and then `open 1`. Do the same for a file of your Downloads, and say `show 1 in explorer` for one that is on your Desktop.
4. Open a file of a drive that is not one of those places (a USB stick, or `D:\`) through the bar, if it can be reached.

Expected: "Notepad: 3 times" and the app that was pressed are listed; the folders of the three places are listed as "Documents › ...", "Downloads › ..." and "Desktop › ..." (OneDrive is not in the words, and nothing begins with C:\Users); the folder of the other drive is not listed.

### ME-07: Learn preferred ways of completing tasks

**the browser that was suggested is kept by the memory, sealed by Windows, and is opened by "open my browser" after a restart**

1. In Settings > Memory switch the memory on and "Learn from how I use Beekeeper" on, and forget any browser that is remembered. Open a browser five times through the bar (`open edge`, closing it between).
2. In **What Beekeeper noticed** press **Remember it as my browser**. The list of memories above gets "my browser is Edge" (or the browser that you used).
3. Quit Beekeeper from its tray icon and start it again. Say `open my browser`.

Expected: The memory lists "my browser is Edge" after the restart, the line of the suggestion is gone, and `open my browser` opens that browser and says "Opening ..." on its card.

### ME-13: Automatic memory consolidation

**the daily tidying runs by itself in the packaged app, and what it did is listed**

1. In Settings > Memory switch "Learn from how I use Beekeeper" on. Say `open notepad` once (close Notepad), so that something is learned. Under **Tidying up** the page says "Not tidied yet." and "Nothing has been tidied yet."
2. Quit Beekeeper from its tray icon and start it again. Do not open Settings. Wait three minutes, then open Settings > Memory.
3. Press **Tidy up now**, answer the question with **Tidy up**, and look under the button.
4. Switch "Learn from how I use Beekeeper" off, press **Show what was learned**, and look at **Tidying up**.

Expected: "Last tidied" shows a time a few minutes ago after the restart (the timer looked two minutes after the start and tidied, though nothing was old), the button says "Nothing needed tidying." right under it and keeps the focus, no line is added to the list for a tidying that did nothing, and with learning off the page offers no tidying. Memories that you asked Beekeeper to keep are as they were.

### ME-14: Personalized recommendations based on previous interactions

**the card in the bar points out that something was noticed, names nothing, and does not come again at once**

1. In Settings > Memory switch "Learn from how I use Beekeeper" and "Suggest things based on what Beekeeper learned" on. Say `open micro` (or the first letters of two apps that begin alike) and press the same app four times and another once, so that the page lists a suggestion under **What Beekeeper noticed**.
2. Close the bar and open it again with its hotkey, and wait a second without typing.
3. Read the card with a screen reader (or Narrator), press Tab and Shift+Tab, then press **Not now**. Open the bar again.
4. In Settings > Memory under **Suggestions in the bar** press **Show suggestions again**, and open the bar once more. Press **Look at it**.
5. Press **Show suggestions again** once more and open the bar so that the card shows. With the card showing, start a private session with the lock button of the bar, and end it.

Expected: The card says only that Beekeeper noticed something about how you open apps and that you decide in Settings > Memory (no app, no word, no number), takes no focus from the input, is announced once, and its three buttons are reachable by keyboard. After **Not now** the chips are back and the card does not come when the bar is opened again (it waits a week). After **Show suggestions again** it comes at the next opening, and **Look at it** opens Settings > Memory at the page of what was noticed. With a task running, in a private session or in read-only mode, the bar shows the chips only. A card that is showing when a private session begins goes at once, and does not come back when the private session ends (it was drawn that day).

### ME-03: Remember previous conversations

**the History of the bar groups the requests into conversations, and deleting a request or a conversation takes it out of the file and of what Beekeeper remembers of the talk**

1. In Settings > Privacy switch **Save conversation history** on. Open the bar and ask three things one after the other within a few minutes (`what time is it`, `open notepad`, `calculate 2 + 2`), and ask `what is the weather` after waiting more than half an hour (or ask it the next day).
2. Open the History of the bar. Read it with Narrator: there is a heading for the day, and the first three requests are under one line with their times and "3 requests"; the later one is alone.
3. Press the trash button at the right of that line (its name is "Delete these 3 requests"). The question says "Delete the 3 requests of this conversation?" and the focus is on **Keep**. Press **Keep**: the focus is back on the trash button. Press it again and press **Delete**.
4. Narrator says "Deleted 3 requests." with how many are left, and the focus is on the list of requests. Open `%APPDATA%\Beekeeper\history.json` in Notepad: the words of the three requests are not in it.
5. Ask `repeat that` or `copy that` right after deleting the last request that you asked, and ask a follow-up that needs the earlier one (`and in Paris?` after a weather request).
6. Press **Clear**, then **Clear** again to confirm: Narrator says that the history was cleared, and `history.json` holds an empty list.
7. Ask two things, pin the bar (the pin button) on its History, open Settings > Privacy and press **Clear history**: look at the bar.

Expected: The three close requests are one conversation and the later one is not; the question about the conversation names 3 requests; after the delete the file does not hold the words of the three requests, there is no `history.json.tmp` or `history.json.exit.tmp` beside it, and Beekeeper no longer knows what was said in them (the follow-up is not understood from them and "copy that" has nothing to copy). A delete while another program holds the file so that it cannot be replaced takes the requests from the list and says that the file on this PC has not been updated yet, and the file is written when that program lets go; a delete while the file cannot be read at all says that nothing was deleted. A request that you made before pressing **Clear** and that was still being answered is not in the history afterwards. A History that is open in the bar is empty at once when Settings clears the history.

### ME-09: Searchable personal memory timeline

**the search of the History marks the words that matched, the filter keeps the conversations as they are, and the page can be used by keyboard and read by a screen reader**

1. Open the History of the bar with a few requests that you typed and some that you said (the microphone) or made with the circle. The row **All**, **Typed**, **Voice** and **Circle** is there only when more than one way was used.
2. Press Tab to the search box (**Search history**) and type `note`: the words of the requests and of their first line that contain it are marked, and the line under the filter says how many requests there are. Type a word that is nowhere: "Nothing matches your search." and "No requests."
3. Clear the box and press **Voice**: only the requests that were said are listed, a conversation that held other requests says "2 of 4 requests" in its line, and the status line is read out once. Press **All**.
4. Put `<b>bold</b>` or `<img src=x onerror=alert(1)>` in a request (type it in the bar) and look for it in the History: it is shown as the letters that were typed, and nothing is made bold or loaded.
5. Press Tab through a row: the buttons that run the request again, copy it and delete it appear when the row has the focus, in that order, and Enter on the delete button deletes only that request.

Expected: The marks are the letters that matched in the words as they were typed (also in capitals), the filter never makes a new conversation of requests that were in one, a screen reader says the count when the search or the filter changes, and the words of a request are only ever text.

### AG-07: The Developer Bee reads a project folder

**a file that is only in the cloud is not fetched by a search**

1. In a project folder that OneDrive keeps (Settings > AI > Let tasks read a project folder), right-click a text file and choose "Free up space", so that it has the cloud icon.
2. Ask: "search my project for" followed by a word of that file.

Expected: The file is not listed or found, it keeps the cloud icon, and OneDrive downloads nothing.

### TO-02: Natural-language file and folder search

**File Explorer shows what "show 1 in explorer" names, selected**

1. Settings > Tools: switch on "Look for files and folders". In Documents put a file called `Plans for May.docx` and a folder called `Plans`.
2. In the bar type `find files named plans for may`, and then `show 1 in explorer`.
3. Type `find folders named plans`, and then `show 1 in explorer`.

Expected: File Explorer opens with the file selected in its folder, and then with the folder selected in the folder above it (a window that is already open is brought forward); no program is started for the file, and the bar says what it did.

### TO-06: Intelligent file organization

**the bar sorts Downloads after a preview, says what it left, and takes it back**

1. Settings > Tools: switch on "Organize files and folders". Put in Downloads a PDF, a photo, a spreadsheet, a file with no extension, a file called `notes.crdownload`, and a file you saved a few seconds ago.
2. In File Explorer set one of the files to hidden (Properties > Hidden).
3. In the bar type `organize my downloads by type`.
4. Read the card: what goes where, how many files, what is left and why. Do not press Yes yet: look in Downloads, and find that nothing has moved.
5. Press Yes. Open Downloads in File Explorer.
6. Press Undo on the result card (or type `undo that`), and open Downloads again.

Expected: The card names each folder with its count and lists what it leaves (the hidden file, the `.crdownload` file, the file saved a moment ago) without any file name in the title. Nothing moves before Yes. After Yes the files are in Documents, Images, Spreadsheets and Other and the result card has an Undo button. After Undo every file is back where it was and the folders that the change made are gone. No file was replaced, copied or deleted (the Recycle Bin has nothing new).

**a file that is only in the cloud (OneDrive "online-only") is left where it is**

1. In a OneDrive folder that is one of Documents, Desktop or Pictures, right-click a file and choose "Free up space", so that it is online-only (a cloud icon).
2. In the bar type `organize my documents`, and read the card.
3. Press Yes, and look at the file.

Expected: The card lists the online-only file as left ("in the cloud only", never downloaded to be sorted); it stays where it is, still online-only (no download was started); the other files are sorted.

**a file that Word has open is left, and nothing breaks**

1. Put `Report.docx` in Downloads and open it in Word; leave it open.
2. In the bar type `organize my downloads`, press Yes.

Expected: The other files are sorted. `Report.docx` (and Word's `~$port.docx` lock file) stays in Downloads, the result card says that a file could not be moved because a program has it open, and Word still saves the document normally.

### TO-07: Bulk file renaming

**the bar renames the files of a folder after a preview, and takes the old names back**

1. Settings > Tools: switch on "Organize files and folders". Put in Downloads `IMG_1.jpg`, `IMG_2.jpg`, `Holiday Notes.TXT`, and a file you saved a few seconds ago.
2. In the bar type `rename the photos in my downloads folder: replace "IMG" with "Trip"` and read the cards. Do not press Yes yet: look in Downloads, and find that nothing was renamed.
3. Press Yes. Open Downloads in File Explorer.
4. Type `rename my files in downloads: replace spaces with underscores and make them lowercase`, press Yes, and look at `Holiday Notes.TXT`.
5. Type `undo the renaming`, press Yes, and look at the names; do it once more for the first renaming.

Expected: The first card says "Rename files in Downloads" with a count and what is left (the file saved a moment ago), and lists `IMG_1.jpg` -> `Trip_1.jpg` and `IMG_2.jpg` -> `Trip_2.jpg` as code. Nothing is renamed before Yes. After Yes the two photos have the new names, the result card has an Undo button, and the ending of every name (.jpg) is as it was. `Holiday Notes.TXT` becomes `holiday_notes.txt` (the ending too is in small letters: that is the only change that an ending ever gets). The undo gives every file the name that it had, letter for letter (`Holiday Notes.TXT`). No file was replaced, copied or deleted.

**a file that only changes the case of its letters is renamed, and its old letters come back**

1. Put `Report.PDF` in Downloads, which is the only file there that is older than a minute.
2. In the bar type `rename my files in downloads to lowercase`, press Yes, and read the name in File Explorer (not in a Windows search, which does not tell case).
3. Type `undo the renaming`, press Yes, and read the name again.

Expected: The result card says "Renamed 1 file" and File Explorer shows `report.pdf`; after the undo it shows `Report.PDF` again, and no file called `.beekeeper-case-` and eight digits is left in the folder (the engine tries the one call that never replaces first, and when Windows refuses it as a name that is taken or as no access, it goes by a name of its own in the folder, and puts the file back under the name that it had when the second call is not made). If the result card says that the file "changed since the preview and kept its name" in either step, neither way worked on this disk: write down the file system of the drive and the answer, as the finding.

**a request that is not understood says what was not, and changes nothing**

1. In the bar type `rename my files in downloads` (no steps), `rename my files` (no folder), and `rename my files in downloads: replace "a with "b"` (a quote that is not closed).
2. Type `rename my files in downloads: add "a/b" at the start`.

Expected: Each of the first three answers with a card that says what is missing and gives an example, and nothing else happens (no preview, no question, no file touched, and the words are not sent to the assistant). The fourth says that it could not make sense of the request: a slash is not a part of a name.

### TO-08: Duplicate file detection

**the Recycle Bin of Windows takes the copies, and never deletes them for good**

1. Settings > Tools: switch on "Find duplicate files". In Downloads copy a file twice beside itself, wait a minute.
2. Type `find duplicate files in downloads`, press "Move to Recycle Bin", and look in the Recycle Bin.
3. In the properties of the Recycle Bin choose to delete files immediately, and do it again.

Expected: The copies are in the Recycle Bin and Restore puts them back; with the bin off, the card says that Windows could not put them there and every file is still in Downloads.

### TO-09: Download folder organization

**the rules that are written in Settings sort Downloads, in their order**

1. Settings > Tools: switch on "Organize files and folders". Under "Rules for Downloads" add `Invoices` with kinds `pdf` and the words `invoice, receipt`, then `Slides` with the kinds `pptx, key`; move the second above the first with its arrow and back.
2. Put in Downloads `Invoice March.pdf`, `holiday.pdf`, `deck.pptx`, `photo.png`, all older than a minute.
3. In the bar type `organize my downloads`, and read the cards. Press Yes.
4. Type `organize my downloads by type` after putting the files back (`undo the sorting`), and read the first card.

Expected: The first sorting is by the rules: `Invoice March.pdf` goes to Invoices, `deck.pptx` to Slides, and `holiday.pdf` and `photo.png` by their kind (Documents, Images); the first card says "by your rules, then by kind of file". Undo puts them all back. By type uses no rule: `Invoice March.pdf` goes to Documents.

### TO-13: Document summarization

**a model on this PC and one in the cloud summarize a real document**

1. Settings > Tools: switch on "Summarize documents"; Settings > AI: a model on this PC (Ollama). In Downloads put a Word document called `budget.docx`.
2. In the bar type `summarize budget.docx`.
3. With a cloud model preferred and "Let a cloud model read what you ask about" on, type it again, look at the question, and press "Send and summarize".

Expected: A summary of the document with "on this PC" under it; then a question that names the file, the model and the number of characters, nothing sent before the press, and a summary with "in the cloud" under it.

### TO-04: Smart clipboard history

**what the history keeps over a restart is sealed, and is gone when it is switched off**

1. Settings > Tools: switch on "Remember what I copy" and "Keep it when Beekeeper closes". Copy a sentence that holds the word `zebrafish`.
2. Open `%APPDATA%\Beekeeper\clipboard` in File Explorer: it holds `clipboard.key` and `clipboard.bin`. Open `clipboard.bin` in Notepad and search it for `zebrafish`.
3. Quit Beekeeper from the tray icon, start it again, and type `show my clipboard history`.
4. Switch "Keep it when Beekeeper closes" off and look at the folder again; switch it on, copy something, then switch "Remember what I copy" off and look again.

Expected: The two files are there and the word is not in `clipboard.bin` (it is bytes that mean nothing); after the restart the list shows the sentence; with either switch off the folder holds no `clipboard.bin` and no `clipboard.key`.

**the sealed file cannot be opened by another user of Windows**

1. With "Keep it when Beekeeper closes" on and a copy kept, copy the folder `%APPDATA%\Beekeeper\clipboard` somewhere that a second user of this PC can read.
2. Sign in as the other user, put the copy in the same place of their own `%APPDATA%\Beekeeper` folder, and start Beekeeper there with the same two switches on.
3. Type `show my clipboard history`.

Expected: The second user sees an empty history: the files could not be opened (the key is sealed for the first user of Windows), and they are removed; nothing of the first user's copies is shown.

**the history keeps what is copied while it is on, and puts it back on the clipboard**

1. Settings > Tools: switch on "Remember what I copy". Copy a sentence in Notepad, a web address in the browser and a line of code in an editor.
2. In the bar type `show my clipboard history`, then `copy number 2 again`, and paste in Notepad.
3. Type `clipboard history search for http`, then `pin number 1`, then `delete number 1`.

Expected: The list shows the three copies, the newest first, each with the program it came from; "copy number 2 again" puts that copy on the clipboard and the paste is exactly it; the search lists only the address; a pinned copy stays at the top; a deleted one is gone from the list and cannot be put back.

**a password manager, a secret and a program on your list are never kept**

1. With "Remember what I copy" on, copy a password with the copy button of your password manager (KeePass, Bitwarden, 1Password), and copy a text that looks like a key (`sk-` followed by 32 letters and digits).
2. Settings > Guardian > Rules for apps: add Notepad with "Never"; copy a sentence in Notepad. Copy a sentence in another program.
3. Type `show my clipboard history`.

Expected: Only the sentence from the other program is listed: not the password, not the text that looks like a key, and nothing that Notepad copied; the list never shows the words of a copy that it left out.

**a private session pauses the history, and turning it off forgets what it kept**

1. With "Remember what I copy" on and two copies kept, start a private session (Guardian > Private session) and copy a new sentence.
2. Type `show my clipboard history` in the private session, then end the session and ask again.
3. Settings > Tools: switch "Remember what I copy" off and on again, then ask again.

Expected: In the private session the bar says that the history is paused and shows nothing; after it ends, the two copies are listed and the sentence copied in the session is not; after switching off and on again the list is empty, and what was on the clipboard when it was switched on is not in it.

### TO-05: Rewrite, summarize and translate clipboard content

**a model rewrites, translates and summarizes what you copied**

1. Settings > AI: add a model on this PC (for example Ollama). Settings > Tools: switch on "Rewrite and translate what I copied".
2. Copy a paragraph in Notepad, keep Notepad open and type `make what I copied more polite`, then `translate my clipboard into Hindi`, then `summarize my clipboard`.
3. Press Copy on one answer and paste in Notepad.
4. Copy a password with the copy button of your password manager, then type `summarize my clipboard`.

Expected: Each answer is a card that says which model wrote it and that the clipboard is unchanged; the paste after Copy is exactly the answer; for the password the bar says that the copy is left alone and no model is asked.

### TO-18: Cross-application content transfer

**what was copied is pasted into the app that you name, after your yes**

1. Settings > Tools: switch on "Paste into other apps". Open Notepad and an empty Word document, and copy a sentence in Notepad.
2. Click in the Word document, open the bar and type `paste what I copied into Word`, then press Paste.
3. Ask to paste into a Command Prompt, into File Explorer and into your password manager.

Expected: The card names Word and shows the sentence; after Paste the sentence is in the document where the cursor was and the bar says "Sent to winword"; the other three are refused and nothing is typed anywhere.

### TO-10: Window management and arrangement

**a window of a program that runs as administrator is reported as refused and not moved**

1. Start Notepad as administrator (in the Start menu: right-click Notepad > Run as administrator) and put it somewhere that is not the left half of the screen. Leave File Explorer open as an ordinary window.
2. Click the Notepad that runs as administrator, open the bar with its hotkey and type `snap this window left`.
3. Click File Explorer, open the bar and type `tile my windows`.

Expected: To the first request the card says that Windows refused (a program that runs as administrator cannot be moved) and the window of Notepad has not moved. To the second the card says it again for Notepad, and File Explorer is arranged all the same.

**a window on a monitor with other scaling lands where it was asked after being moved from the other monitor**

1. On a PC with two monitors at different scaling (for example 100% and 150%: Settings > System > Display), open Notepad on the monitor at 100%.
2. Click it, open the bar and type `move this window to my other monitor`; measure where the visible frame of Notepad is on the monitor at 150% (a screenshot, or the ruler of Snipping Tool).
3. Type `snap this window left` and measure again. Drag Notepad by hand back to the monitor at 100% and type `snap this window right`, and measure.

Expected: After each request the visible frame is where the words say on the monitor that the window is on, to the pixel (on the edge of the monitor and on its middle line), at both scalings. The window is not left larger or smaller than the place by the change of scaling, and the card says that it was snapped, and not that the window did not end up where it was put.

### TO-16: Focus mode

**focus mode does not minimize a window that has no button in the taskbar (a dialog that its program owns, a tool window)**

1. Switch on Settings > Tools > Focus mode and Arrange my windows, and name `notepad` in Settings > Tools > Focus.
2. Open Notepad, choose File > Open (the dialog that Notepad owns), and leave the dialog open. Open the bar and say `focus for 5 minutes`.
3. Wait ten seconds, then look at the taskbar and at the screen.
4. Close the dialog, and wait ten more seconds.

Expected: While the dialog is open it is not minimized and Notepad is not left blocked behind a window that cannot be found (Notepad is minimized only when the dialog is closed, or not at all while the dialog is the one that is in front). The dialog has no button in the taskbar, and nothing that focus mode does leaves a window that cannot be brought back.

## How to read this

- **PASS**: the automated checks of the row passed on this PC. That says nothing of the manual steps of the row in docs/WINDOWS-VERIFICATION.md, and every row has some.
- **FAIL**: an automated check failed: its message is under Failures.
- **SKIPPED**: the row has automated checks and none of them ran.
- **MANUAL**: the row has no automated check: the steps in docs/WINDOWS-VERIFICATION.md are the only evidence.
- **Manual checks**: checks that no program can make, listed with their steps when a row has any: a person makes them, and what they find is the only evidence for what they cover, whatever the status of the row.
- A row moves from built to shipped only when its checklist steps were done too, and the other conditions were met: the rules are in docs/ROADMAP.md, "Rules for changing a status".
