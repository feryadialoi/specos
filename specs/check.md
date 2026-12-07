# Check

`specos check` runs the tests linked to each requirement and says which hold.

## Requirements

- R1: Each requirement is pass (every linked test passed), fail (a linked test failed) or no test.
- R2: A test linked to several requirements runs once.
- R3: A tag that names no existing requirement is reported, and makes the check fail.
- R4: A skipped or ignored test proves nothing: it shows as SKIPPED, and a requirement whose tests did not fail but include a skipped one has no test.
- R5: A file with several tagged tests runs once, and each test takes its result from that run; a test the run does not settle (it failed, it is not named, or the tool names no tests and the run was not clean) runs again on its own.
