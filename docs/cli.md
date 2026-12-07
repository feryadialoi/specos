# CLI reference

All commands work from any folder inside the project: SpecOS walks up to the nearest folder that
holds `specs/`.

| Command | What it does | Exit code |
|---|---|---|
| `specos new <name>` | Create `specs/<name>.md` from a template | 0, or 2 if it exists |
| `specos list [--json]` | The specs and their requirement counts | 0 |
| `specos show <spec> [--json]` | A spec and the tests linked to each requirement, without running them | 0 |
| `specos check [<spec>...] [--json]` | Run the linked tests and report each requirement | 0 all pass, 1 not |
| `specos lint [<spec>...] [--json]` | Requirements a test cannot prove as written | 0 none, 1 any |
| `specos diff [--base <ref>] [--json]` | Requirements and laws added, changed or removed since `<ref>` | 0, or 1 when one was removed or a law restated |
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
one in the current folder.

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
    "requirements": [{ "id": "R1", "text": "A wrong password returns 401.", "line": 3 }],
    "problems": []
  }
]
```

## `specos show`

```
$ specos show login
specs/login.md

# Login
...

Linked tests:
  R1  TestWrongPassword login_test.go:6
  R2  TestRight login_test.go:12
  R3  no test
```

`--json` prints `{"spec": <spec>, "tests": [<tag>...]}`, where each tag has `spec`,
`requirement`, `file`, `tag_line`, `test_line` and `test_name`.

## `specos check`

```
$ specos check login
specs/login.md  Login  1/3
  ✗ R1  TestWrongPassword  login_test.go:6  FAIL
        login_test.go:8  want 401, got 403
  ✓ R2  TestRight  login_test.go:12
  · R3  no test  (Five failures lock the account.)
1 of 3 requirements pass
```

With no names it checks every spec. Lines starting with `!` are problems: an unknown tag or a
requirement id used twice.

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
          "id": "R1",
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

Use it in CI with the GitHub Action `feryadialoi/specos`: see [CI](ci.md).

### Other outputs from the same run

The tests run once; these write the same report in other shapes too, for CI:

| Option | Writes |
|---|---|
| `--json-out <file>` | The JSON report, while the terminal gets the text |
| `--summary <file>` | A Markdown summary, appended: what needs work first, then every spec folded. On GitHub, `--summary "$GITHUB_STEP_SUMMARY"` shows it on the run's page |
| `--html <file>` | A traceability page: each requirement with its kind (requirement, state, flow, integration, API), its spec line, and the tests and laws that prove it |
| `--annotate` | GitHub annotations: an error at a failing test's failure, an error at the spec line of a requirement with no test, a warning at a skipped test |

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
specs/search.md:7  R2: "fast" is vague; say it with a number a test can check
specs/orders.md:41  A3: GET /orders has no response marked; put `# A<n>` after the response it must return
2 findings
```

| Finding | When |
|---|---|
| Vague word | `fast`, `secure`, `easy`, `robust`, `appropriate` and the like, with no number in the requirement. A word in backticks or quotes is named, not used |
| No text | A requirement such as `- R1:` with nothing after it |
| Unanswered operation | An `A` id on an OpenAPI operation, and none on any of its responses |
| Spec problem | An id used twice |

`--annotate` prints each as a GitHub warning.

## `specos diff`

```
$ specos diff --base main
specs/feed.md
  ~ feed.R2  Pages hold 20 posts.
      now: Pages hold 50 posts.
  - feed.R5  Deleted posts leave the feed at once.
bend/feed/LAWS.bend
  ~ law limit_at_most  [feed.R2] law limit_at_most: {length(limit(n, xs)) <= n}
      now: [feed.R2] law limit_at_most: {length(limit(n, xs)) <= n + 1}
since main: 0 added, 1 changed, 1 removed requirements; 0 added, 1 changed, 0 removed laws
weakened: a requirement or law was removed or a law restated; review it, then allow it
```

It compares the working tree with where the branch left `<ref>` (default `main`), uncommitted
and new files included. A removed requirement or law, or a restated law (its statement or its
tags changed, spacing aside), weakens what the project promises: exit code 1, and `--annotate`
prints an error for each. `--allow-removals` reports them as warnings and exits 0, for after a
review. `--summary <file>` appends a table of the changes.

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
