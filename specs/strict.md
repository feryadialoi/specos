# Strict

`specos check --strict` catches tests that pass without the code they are meant to prove.

## Requirements

- R1: Each requirement that passes and is new since the base (added or reworded in its spec, or with a test tag that was not there) runs again with every other changed file (the code) as it was at the base, in a separate git worktree that is removed afterwards; the working tree is not touched.
- R2: A requirement whose tests still pass without the change is reported as passing without it, with a GitHub warning under `--annotate`; it does not fail the check, since a new requirement may keep behaviour that was already there.
- R3: When no code changed since the base, nothing is tried and the check is not affected.
