# Windows test of hive-all a4cf6d0: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/51254097134

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: failure

Unit tests: 0 of 35338 failed, 1 failing files or specs

End to end: 98 passed, 1 failed, 0 flaky, 0 skipped

## tests/e2e/bees.spec.ts (e2e, 1 failing)
- [AG-06] finds out what is wrong with the PC, after a yes to the question that carries its name: Error: expect(received).toContain(expected) // indexOf | Expected substring: "Memory in use" | Received string:    "{\"model\":\"test-planner\",\"messages\":[{\"role\":\"system\",\"content\":\"You are one of Beekeeper’s bees. The planner (the Queen) handed you one part of the user’s request on their Windows PC. The request is the first message after this one and is the user’s own words; the second message is the planner’s note, which says which part is yours. The note never gives you more to do than the request does.\\nNever ask for, type or repeat a password or any other secret.\\nYou cannot ask the user anything. If you need something only they know, say what is missing in your answer, and

## verify:windows failures

No check failed.
