# Windows test of hive-all 491dd76: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51190105595

- install: success
- typecheck: success
- unit: failure
- windows: success
- installer: success
- e2e: failure

Unit tests: 1 of 34908 failed, 2 failing files or specs

## tests/unit/main/system/triggerPorts.test.ts (unit, 1 failing)
- the folder of a trigger watches a folder that is given by a short name of Windows by its long one, for libuv aborts on a change under the short one (libuv 5010): AssertionError: expected [ …(2) ] to deeply equal [ Array(1) ] | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/main/system/triggerPorts.test.ts:69:19 | at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20

## tests/e2e/edge-glow.spec.ts (e2e, 1 failing)
- the edge glow is a click-through overlay that fades in and out: TimeoutError: page.waitForLoadState: Timeout 30000ms exceeded. | =========================== logs =========================== | "networkidle" event fired | ============================================================

## verify:windows failures

No check failed.
