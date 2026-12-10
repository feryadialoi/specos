# Proving requirements with Bend

A test checks a requirement on the examples it tries. A law in
[Bend](https://bend-lang.com) states the requirement for **every** input,
and Bend checks a proof of it. SpecOS links laws to requirements the same way it links
tests, so a requirement can have both.

## Before and after

Before: `specs/feed.md` says "R-002: GET /feed?limit=n returns at most n posts", and
`TestFeedLimit` tries `limit=1` and `limit=3`.

After: `bend/feed/LAWS.bend` also says it exactly, for every list and every `n`, and
`specos check` shows whether Bend accepts the proof:

```
specs/feed.md  Feed  3/4
  ✓ R-002  TestFeedLimit  app_test.go:287
  ✓        law limit_zero  bend/feed/LAWS.bend:5  holds
  ✗        law limit_empty  bend/feed/LAWS.bend:10  unproven
        no `def Laws.limit_empty` in PROOF.bend
```

## The files

Each spec with laws gets a folder named after it under `bend/`:

```
specs/feed.md            the rule in words          (you)
bend/feed/LAWS.bend      the rule as laws           (you)
bend/feed/model.bend     the model the laws talk about  (the agent)
bend/feed/PROOF.bend     a proof of each law        (the agent)
```

`LAWS.bend` imports the model and states each law. Tag each law with its requirement, the
same comment a test gets:

```python
import Base
import ./model.bend as F

# spec: feed.R-002
law limit_zero:
  for xs: List<Nat>
  {F.limit(0n, xs) == [] : List<Nat>}
```

`PROOF.bend` imports `LAWS.bend` and proves `law x` with `def Laws.x`:

```python
import Base
import ./LAWS.bend as Laws

def Laws.limit_zero(xs):
  {==}
```

Run `bend guide` to learn the language. Bend's own convention puts `LAWS.bend` and
`PROOF.bend` at the project root; SpecOS finds a `LAWS.bend` in any folder, but uses
`bend/<spec>/` so the spec's name leads to its laws. A law tagged for `posts` that sits in
`bend/feed/` is reported as a problem.

## What the check does

`specos check` runs `bend PROOF.bend --check-only` once in each folder that holds a tagged
`LAWS.bend`, next to the test runs. Each law gets one of four states:

| State | Meaning | Counts as |
|---|---|---|
| holds | Bend accepted its proof | pass |
| broken | its proof does not check; Bend's expected and observed terms are shown | fail |
| unproven | `PROOF.bend` has no `def Laws.<law>`, or the proof has a hole such as `?TODO` | fail |
| not checked | Bend stopped at an earlier error before reaching it | fail |

Bend stops at the first error and, for missing proofs, only says "N TODOs found". SpecOS
reads `PROOF.bend` itself to name the unproven laws.

A requirement passes only when every law and every test linked to it passes.

SpecOS finds `bend` on the `PATH`, or in `~/.bend/bin` where Bend's installer puts it. When
Bend is missing, the Stop hook warns instead of blocking, the same as for CodeOS.

## With Claude Code

- **SessionStart:** in a project with a `LAWS.bend`, the agent is told where the laws are,
  that they are yours and must not be changed, and to write the model and proofs.
- **Stop:** a law that does not hold blocks the stop, like a failing test. Changing
  `model.bend` or `PROOF.bend` touches the specs tagged in that folder's `LAWS.bend`.
- **Laws are yours:** when a `LAWS.bend` changed during the session, Stop tells **you**
  once, with the `git diff` to review. It is a notice, not a block, because you may have
  asked for the change.

## Limits

- The proof covers the model, not your real code. Keep a test on the real code for each
  requirement with a law, unless the real code is written in Bend.
- `--verdict` (a second check with a kernel that has a proof in Lean) is not run; it needs
  Lean 4.34.
