# Windows test of hive-all 8149ed9: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51113688109

- install: success
- typecheck: success
- unit: success
- windows: failure
- installer: success
- e2e: success

Unit tests: 0 of 34059 failed, 0 failing files or specs

## verify:windows failures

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
