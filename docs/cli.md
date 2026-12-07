# CLI reference

All commands work from any folder inside the project: SpecOS walks up to the nearest folder that
holds `specs/`.

| Command | What it does | Exit code |
|---|---|---|
| `specos new <name>` | Create `specs/<name>.md` from a template | 0, or 2 if it exists |
| `specos list [--json]` | The specs and their requirement counts | 0 |
| `specos show <spec> [--json]` | A spec and the tests linked to each requirement, without running them | 0 |
| `specos check [<spec>...] [--json]` | Run the linked tests and report each requirement | 0 all pass, 1 not |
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
