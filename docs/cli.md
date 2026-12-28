# CLI reference

All commands work from any folder inside the project: SpecOS walks up to the nearest folder that
holds `specs/`.

| Command | What it does | Exit code |
|---|---|---|
| `specos new <name>` | Create `specs/<name>.md` from a template | 0, or 2 if it exists |
| `specos list [--json]` | The specs and their requirement counts | 0 |
| `specos show <spec> [--json]` | A spec and the tests linked to each requirement, without running them | 0 |
| `specos check [<spec>...] [--json]` | Run the linked tests and report each requirement | 0 all pass, 1 not |
| `specos lint [<spec>...] [--json]` | Requirements a test cannot prove as written, diagrams and API blocks not drawn right | 0 none, 1 any |
| `specos diff [--base <ref>] [--json]` | Requirements and laws added, changed or removed since `<ref>` | 0, or 1 when one was removed or a law restated |
| `specos migrate [<spec>...] [--dry-run]` | Rewrite old ids (`R3`, `S1`, ...) to new ones (`R-003`, `ST-001`, ...) in the specs, their tags and LAWS.bend | 0, or 2 when a new id would clash |
| `specos hook` | The Claude Code hooks; reads the hook JSON on stdin | 0 |
| `specos mcp` | MCP server on stdio | 0 |
| `specos --version` | Print the version | 0 |
| `specos update [--check] [--force]` | Install the latest release when it is newer (`--check` only says so) | 0, or 1 when `--check` finds a newer one |

A spec can be named by id (`login`, `auth/reset`) or by path (`specs/login.md`). Exit code 2
means a usage error, such as an unknown spec or no `specs/` folder.

## `specos new`

```
$ specos new auth/reset-password
/path/to/project/specs/auth/reset-password.md
```

Creates the folders it needs. Without a `specs/` folder above the current folder, it creates
one in the current folder. The file has an example block for each part of a design (diagrams,
OpenAPI, an HTTP message), then requirements with a `Why:` line and an acceptance criterion,
success criteria and assumptions; see
[Writing specs](writing-specs.md#start-a-spec).

## `specos list`

```
$ specos list
login  Login  3 requirements  (specs/login.md)
```

`--json` prints an array of specs:

```json
[
  {
    "id": "login",
    "path": "specs/login.md",
    "title": "Login",
    "requirements": [
      { "id": "R-001", "kind": "requirement", "text": "5 wrong passwords lock the user.", "line": 5, "why": "stops guessing." },
      { "id": "AC-001", "kind": "acceptance", "text": "Given 5 wrong, when right, then 423.", "line": 7, "parent": "R-001" }
    ],
    "success": [{ "id": "SC-001", "kind": "success", "text": "Sign in answers in under 200 ms.", "line": 11 }],
    "assumptions": [{ "id": "AS-001", "kind": "assumption", "text": "The users table is reused.", "line": 15 }],
    "problems": []
  }
]
```

`kind` is `requirement`, `acceptance`, `state`, `flow`, `integration`, `api`, `success` or
`assumption`. `parent` is set on an acceptance criterion, `why` when a `Why:` line gives one.

## `specos show`

```
$ specos show login
specs/login.md

# Login
...

Linked tests:
  R-001  no test
      Why: stops password guessing.
    AC-001 (R-001)  TestLocked login_test.go:6
    AC-002 (R-001)  no test
  R-002  TestRight login_test.go:12
Success criteria (measured, never blocking):
  SC-001  BenchmarkSignIn login_test.go:30
Assumptions (taken as true, not tested):
  AS-001  The users table is reused.
```

`--json` prints `{"spec": <spec>, "tests": [<tag>...]}`, where each tag has `spec`,
`requirement`, `file`, `tag_line`, `test_line` and `test_name`.

## `specos check`

```
$ specos check login
specs/login.md  Login  1/3
  ✗ R-001  TestWrongPassword  login_test.go:6  FAIL
        login_test.go:8  want 401, got 403
  ✓ R-002  TestRight  login_test.go:12
  · R-003  no test  (Five failures lock the account.)
1 of 3 requirements pass
```

With no names it checks every spec. Lines starting with `!` are problems: an unknown tag, a
requirement id used twice, an acceptance criterion under no requirement, or a tag naming an
assumption.

A spec with acceptance criteria and success criteria shows them like this:

```
specs/login.md  Login  1/3
  · R-001  not met: AC-002 has no test
    ✓ AC-001 (R-001)  TestLocked  login_test.go:6
    · AC-002 (R-001)  no test  (Given 4 wrong passwords, when the right password is sent, then 200.)
  ✓ SC-001  BenchmarkSignIn  login_test.go:30  measured, does not block
1 of 3 requirements pass
```

Each acceptance criterion sits under its requirement with both ids. A requirement with criteria
passes only when each of them passes; with no test of its own it shows the criteria not met. A
success criterion is measured, failing or not measured, and never counts toward the totals or
the exit code.

`--json`:

```json
{
  "ok": false,
  "passed": 1,
  "total": 3,
  "specs": [
    {
      "id": "login",
      "path": "specs/login.md",
      "title": "Login",
      "passed": 1,
      "total": 3,
      "requirements": [
        {
          "id": "R-001",
          "kind": "requirement",
          "text": "A wrong password returns 401.",
          "status": "fail",
          "tests": [
            {
              "file": "login_test.go",
              "line": 6,
              "name": "TestWrongPassword",
              "run": {
                "passed": false,
                "summary": "FAIL\texample.com/login\t0.392s",
                "failures": [{ "place": "login_test.go:8", "message": "want 401, got 403" }],
                "note": "",
                "error": null
              }
            }
          ]
        }
      ],
      "problems": []
    }
  ],
  "unknown_tags": []
}
```

`status` is `pass`, `fail` or `no_test`. `run.error` is set when the test could not run at all.
Each requirement also has `kind`, and when they apply `parent`, `why` and `unmet` (the
acceptance criteria not met, such as `"AC-002 has no test"`). Each spec has `success` (each with
`measure`: `measured`, `failing` or `not_measured`, and its tests) and `assumptions`.

Use it in CI with the GitHub Action `feryadialoi/specos`: see [CI](ci.md).

### Other outputs from the same run

The tests run once; these write the same report in other shapes too, for CI:

| Option | Writes |
|---|---|
| `--json-out <file>` | The JSON report, while the terminal gets the text |
| `--summary <file>` | A Markdown summary, appended: what needs work first, then every spec folded. On GitHub, `--summary "$GITHUB_STEP_SUMMARY"` shows it on the run's page |
| `--html <file>` | A traceability page: each requirement with its kind (requirement, acceptance criterion, state, flow, integration, API), its reason, its spec line, and the tests and laws that prove it; then the success criteria and the assumptions |
| `--annotate` | GitHub annotations: an error at a failing test's failure, an error at the spec line of a requirement with no test, a warning at a skipped test, a warning at a failing success criterion |

### Skipped tests and file runs

A skipped or ignored test (`t.Skip`, `#[ignore]`, `pytest.skip`) proves nothing: it shows as
`SKIPPED`, and its requirement counts as having no test. A file with several tagged tests runs
once (`codeos test <file>`), and each test takes its own result from that run; a test the run
does not settle, such as one that failed, runs again on its own for its failure details.

### `--strict`

```
$ specos check --strict --base main
...
! feed.R16  passes without the change: check that its tests test it  (Without `q` the feed is not filtered.)
strict: 19 of 21 changed requirements fail without the 3 changed code files
```

Each requirement new since `<ref>` (added or reworded, or with a new test tag) runs again in a
separate git worktree, with every changed file that holds no tag (the code) as it was at
`<ref>`. A test that still passes there does not depend on the change. That is a warning, not a
failure: a new requirement may keep behaviour that was already there, which rightly passes. In
Rust, where tests live in the same file as the code, a changed file holds tags, so it is not
put back; `--strict` fits projects whose tests sit in their own files (Go, Python, JS).

## `specos lint`

```
$ specos lint
specs/search.md:7  R-002: "fast" is vague; say it with a number a test can check
specs/orders.md:41  A3: GET /orders has no response marked; put `# A<n>` after the response it must return
2 findings
```

| Finding | When |
|---|---|
| Vague word | `fast`, `secure`, `easy`, `robust`, `appropriate` and the like, with no number in the requirement. A word in backticks or quotes is named, not used |
| No text | A requirement such as `- R-001:` with nothing after it |
| Needs clarification | A requirement or success criterion holding `[NEEDS CLARIFICATION` (spec-kit's marker), not in quotes: no test can prove it until a person answers |
| Unanswered operation | An `API-` (or `A`) id on an OpenAPI operation, and none on any of its responses |
| Drawn in text | Arrows such as `──►` or `a --> b` in a code block with no language, or `text` |
| Starter left | A block still as `specos new` wrote it |
| Diagram not drawn | It is empty, starts with an unknown type, or a C4 relation names something not declared |
| API block not drawn right | OpenAPI that is not valid YAML, lacks `openapi`, `info` or `paths`, has a `$ref` to nothing, or a text cut off at an unquoted comma |
| Spec problem | An id used twice, or an acceptance criterion under no requirement |

`--annotate` prints each as a GitHub warning.

## `specos diff`

```
$ specos diff --base main
specs/feed.md
  ~ feed.R-002  Pages hold 20 posts.
      now: Pages hold 50 posts.
  - feed.R-005  Deleted posts leave the feed at once.
bend/feed/LAWS.bend
  ~ law limit_at_most  [feed.R-002] law limit_at_most: {length(limit(n, xs)) <= n}
      now: [feed.R-002] law limit_at_most: {length(limit(n, xs)) <= n + 1}
since main: 0 added, 1 changed, 1 removed requirements; 0 added, 1 changed, 0 removed laws
weakened: a requirement or law was removed or a law restated; review it, then allow it
```

It compares the working tree with where the branch left `<ref>` (default `main`), uncommitted
and new files included. A removed requirement or law, or a restated law (its statement or its
tags changed, spacing aside), weakens what the project promises: exit code 1, and `--annotate`
prints an error for each. `--allow-removals` reports them as warnings and exits 0, for after a
review. `--summary <file>` appends a table of the changes.

Success criteria and assumptions are compared too. One changed or removed is listed and, under
`--annotate`, a warning; it never fails the diff. The totals line adds them when there are any:
`...; 0 added, 1 changed, 0 removed success criteria; 1 added, 1 changed, 0 removed assumptions`.

## `specos migrate`

```
$ specos migrate login --dry-run
specs/login.md:5  R1 -> R-001
specs/login.md:12  S1 -> ST-001
login_test.go:3  login.R1 -> login.R-001
bend/login/LAWS.bend:7  login.R1 -> login.R-001
would change 4 ids and tags
```

Rewrites old ids to new ones with the same number (`R3` to `R-003`, `S1` to `ST-001`, `F1` to
`FL-001`, `I1` to `IN-001`, `A1` to `API-001`) in the spec, in every tag naming them and in
LAWS.bend tags. With no names it migrates every spec. `--dry-run` prints the changes and writes
nothing. When a new id would clash with one the spec already has, it stops and writes nothing.
Ids mentioned in prose are not changed.

## `specos hook`

Reads one Claude Code hook event as JSON on stdin and prints the answer, or nothing.

| Event | Output |
|---|---|
| `SessionStart` | `{"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": "..."}}` |
| `Stop`, specs not met | `{"decision": "block", "reason": "<report>"}` |
| `Stop`, 4th try or CodeOS missing | `{"systemMessage": "..."}` |
| Anything else | nothing |

The block count per session lives in `$TMPDIR/specos/<session_id>.blocks`.

## `specos mcp`

A JSON-RPC 2.0 server on stdin and stdout, one message per line, with the tools `spec_read` and
`spec_status`. See [Claude Code](claude-code.md#the-mcp-tools).
